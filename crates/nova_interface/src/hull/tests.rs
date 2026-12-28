//! Live-tree tests for the Hull pane: section codes, the repair message
//! path, the scene's local-space placement and orbit input, and window-space
//! picking.

use bevy::{
    ecs::system::RunSystemOnce,
    input::InputPlugin,
    state::app::StatesPlugin,
    ui::{ComputedNode, InteractionDisabled, UiGlobalTransform},
    ui_widgets::{Activate, Button},
};
use nova_events::prelude::EntityId;
use nova_gameplay::{prelude::*, test_support::test_items, PauseStates};
use nova_input::prelude::{InputSource, RegisterInputActions};
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::{Amount, AmountChanged, AmountField, Tooltip, TooltipCard, VerbGate},
    theme::{
        base::base_ui_themes, resolve_theme, ActiveUiTheme, UiColorType, HARDWARE_THEME_ID,
        PHOSPHOR_THEME_ID,
    },
    widget::{ButtonCueType, TextFieldFocused, ThemedBorder, ThemedFill, ThemedImageTint},
};

use super::{
    app::*,
    catalogue::{spawn_hull_catalogue, update_hull_catalogue},
    delete::{apply_hull_lost_remove_commands, SectionDeleteRefusal},
    panel::{update_hull_section_job, update_hull_section_views, HullSectionHead, HullSectionJob},
    refit::{apply_hull_add_commands, SectionAddCommand},
    rescue::{update_hull_rescue, HullRescueBill},
    scene::*,
    sections::*,
    *,
};
use crate::{
    craft::{apply_craft_start_commands, CraftAskType, CraftRuntime, CraftStartCommand},
    icons::{InterfaceIcons, SectionIconType},
    observe::{HullPaneView, SectionBadgeView, VerbStateType, VerbView},
    pane::InterfacePaneType,
    pointer_rig::{click_at, hear_ui_cues, pane_pointer_rig, settle, take_cues, PanePointerRig},
    terminal::NovaOsCloseTransition,
};

/// Spawn a scripted player ship: a hull, a turret (with ammo, critically
/// damaged) and a healthy thruster. Sections carry NO `SectionCode` yet, so
/// `assign_section_codes` mints them (HULL-1 / PDC-1 / THR-1).
fn spawn_scripted_ship(world: &mut World) -> (Entity, Entity, Entity, Entity) {
    let ship = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            GlobalTransform::from(Transform::from_xyz(0.0, 0.0, 0.0)),
            Name::new("NOVA"),
        ))
        .id();
    let section_base = |name: &str, id: &str, xyz: Vec3| {
        (
            SectionMarker,
            Name::new(name.to_string()),
            EntityId::new(id.to_string()),
            Transform::from_translation(xyz),
            GlobalTransform::from(Transform::from_translation(xyz)),
            SectionCollider::Cuboid { size: Vec3::ONE },
            ChildOf(ship),
        )
    };
    let hull = world
        .spawn((
            section_base("Block Hull", "cube_a", Vec3::ZERO),
            HullSectionMarker,
            SectionClass::Hull,
            Health {
                current: 80.0,
                max: 100.0,
            },
        ))
        .id();
    let turret = world
        .spawn((
            section_base("Bow gun", "cube_b", Vec3::new(2.0, 0.0, 0.0)),
            TurretSectionMarker,
            SectionClass::Turret,
            Health {
                current: 12.0,
                max: 60.0,
            },
            SectionAmmo {
                rounds: 2,
                capacity: 6,
            },
        ))
        .id();
    let thruster = world
        .spawn((
            section_base("Main drive", "cube_c", Vec3::new(-2.0, 0.0, 0.0)),
            ThrusterSectionMarker,
            SectionClass::Thruster,
            Health {
                current: 100.0,
                max: 100.0,
            },
        ))
        .id();
    (ship, hull, turret, thruster)
}

#[test]
fn section_codes_assigned_and_resolve() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<HullViewSubject>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    let (_ship, hull, turret, thruster) = spawn_scripted_ship(app.world_mut());

    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();

    // Codes minted per kind, stable-indexed by the authored id order.
    assert_eq!(app.world().get::<SectionCode>(hull).unwrap().0, "HULL-1");
    assert_eq!(app.world().get::<SectionCode>(turret).unwrap().0, "PDC-1");
    assert_eq!(app.world().get::<SectionCode>(thruster).unwrap().0, "THR-1");

    // A code resolves back to its section, case-insensitively.
    let resolved = app
        .world_mut()
        .run_system_once(|s: HullSections| s.resolve("pdc-1").map(|v| v.entity))
        .unwrap();
    assert_eq!(resolved, Some(turret));

    // A second run is idempotent: no new codes, same values.
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    assert_eq!(app.world().get::<SectionCode>(turret).unwrap().0, "PDC-1");
}

#[test]
fn ship_repair_starts_a_plate_job_that_spends_nothing_up_front() {
    // A repair command queues the selected whole plates as a job on the
    // section. Nothing is spent and Health does not move now: the nova_ship
    // tick fits the plates over game time. Plates other jobs queued are not
    // free, a section runs one job, and every refusal starts nothing.
    let items = test_items();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();
    // A scheduled system keeps one reader cursor, so each frame reads only its
    // own commands; a `run_system_once` reader would replay older ones.
    app.add_systems(Update, apply_hull_recovery_commands);
    let (ship, hull, turret, thruster) = spawn_scripted_ship(app.world_mut());
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    let repair = |app: &mut App, targets: &[(Entity, u32)]| {
        for &(target, requested_plates) in targets {
            let press = repair_press(app.world(), target, requested_plates);
            app.world_mut().write_message(press);
        }
        app.update();
    };
    let health = |app: &App, section: Entity| app.world().get::<Health>(section).unwrap().current;
    let plates = |app: &App, ship: Entity| {
        app.world()
            .get::<ShipInventory>(ship)
            .unwrap()
            .count(&ItemDesignId::from("base/HullPlate"))
    };
    let queued = |app: &App| -> Vec<(Entity, u32)> {
        app.world()
            .get::<ShipRepairJobs>(ship)
            .map(|jobs| {
                jobs.0
                    .iter()
                    .map(|job| match job.work {
                        RepairWorkType::Plates { entity, queued, .. } => (entity, queued),
                        RepairWorkType::Rebuild { .. } => unreachable!("a repair press"),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let stock = |count| {
        ShipInventory::new(
            &items,
            400_000,
            [(ItemDesignId::from("base/HullPlate"), count)],
        )
    };

    // No plates: the P key still sends, and no job starts.
    repair(&mut app, &[(hull, 1)]);
    assert!(
        queued(&app).is_empty(),
        "a repair with no plates is not queued"
    );

    // Two commands in one frame: the first queues 1 plate on HULL-1 at 80/100,
    // the second sees that job and refuses.
    app.world_mut().entity_mut(ship).insert(stock(2));
    repair(&mut app, &[(hull, 1), (hull, 1)]);
    assert_eq!(queued(&app), vec![(hull, 1)]);
    assert_eq!(health(&app, hull), 80.0, "a queued job fits nothing yet");
    assert_eq!(plates(&app, ship), 2, "a queued job spends nothing");

    // PDC-1 at 12/60: 2 plates exceed the 1 plate the HULL-1 job leaves free;
    // 1 plate queues beside the HULL-1 job.
    repair(&mut app, &[(turret, 2)]);
    assert_eq!(queued(&app), vec![(hull, 1)]);
    repair(&mut app, &[(turret, 1)]);
    assert_eq!(queued(&app), vec![(hull, 1), (turret, 1)]);
    assert_eq!(health(&app, turret), 12.0);

    // A collapse-disabled section with HP left refuses and keeps its marker.
    app.world_mut().entity_mut(ship).insert(stock(5));
    app.world_mut().entity_mut(thruster).insert((
        Health {
            current: 50.0,
            max: 100.0,
        },
        IntegrityDisabledMarker,
    ));
    repair(&mut app, &[(thruster, 1)]);
    assert_eq!(queued(&app).len(), 2);
    assert!(app
        .world()
        .entity(thruster)
        .contains::<IntegrityDisabledMarker>());

    // Another ship's section and an id no section carries: silent, and no
    // job starts on either ship.
    let other = app.world_mut().spawn((SpaceshipRootMarker, stock(4))).id();
    app.world_mut().spawn((
        SectionMarker,
        HullSectionMarker,
        SectionClass::Hull,
        SectionCode("HULL-9".to_string()),
        EntityId::new("foreign".to_string()),
        Health {
            current: 40.0,
            max: 100.0,
        },
        ChildOf(other),
    ));
    for section in ["foreign", "gone"] {
        app.world_mut().write_message(SectionRecoveryCommand {
            section: section.to_string(),
            ask: RecoveryAskType::Repair { plates: 1 },
        });
    }
    app.update();
    assert!(app.world().get::<ShipRepairJobs>(other).is_none());
    assert_eq!(queued(&app).len(), 2);
}

#[test]
fn scene_blocks_use_local_space_when_ship_off_origin() {
    // Regression: the schematic scene is anchored at the origin and blocks sit
    // at each section's LOCAL offset; `project_hull_blips` projects that SAME
    // local offset, so blocks and blips stay aligned no matter where the ship
    // flies. Build the scene with the ship root far from the world origin and
    // assert the block sits at the local offset (not the off-origin world
    // position, which the old code projected the blips from).
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, AssetPlugin::default()));
    app.init_asset::<Image>();
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<ActiveUiTheme>();
    app.insert_resource(InterfaceIcons::blank());
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);

    let ship_world = Vec3::new(500.0, -200.0, 900.0);
    let ship = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            Transform::from_translation(ship_world),
            GlobalTransform::from(Transform::from_translation(ship_world)),
            Name::new("NOVA"),
        ))
        .id();
    let local_offset = Vec3::new(2.0, 0.0, 0.0);
    let turret = app
        .world_mut()
        .spawn((
            SectionMarker,
            Name::new("Bow gun"),
            EntityId::new("cube_b"),
            Transform::from_translation(local_offset),
            GlobalTransform::from(Transform::from_translation(ship_world + local_offset)),
            SectionCollider::Cuboid { size: Vec3::ONE },
            ChildOf(ship),
            TurretSectionMarker,
            SectionClass::Turret,
            Health {
                current: 60.0,
                max: 60.0,
            },
        ))
        .id();
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    app.world_mut().run_system_once(manage_hull_scene).unwrap();

    // The block is placed at the LOCAL offset, not the off-origin world pos.
    let block_pos = app
        .world_mut()
        .query_filtered::<(&HullBlock, &Transform), With<HullBlock>>()
        .iter(app.world())
        .find(|(block, _)| block.section == turret)
        .map(|(_, t)| t.translation);
    assert_eq!(
        block_pos,
        Some(local_offset),
        "the schematic block sits at the LOCAL offset, in the same space the blips project from",
    );
}

/// The scene lives while the Hull pane is shown and goes with a switch to Map.
#[test]
fn ship_scene_follows_the_ship_pane() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<ActiveUiTheme>();
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);
    app.update();

    app.world_mut().run_system_once(manage_hull_scene).unwrap();
    assert!(app.world().resource::<HullRuntime>().active);

    *app.world_mut().resource_mut::<InterfacePaneType>() = InterfacePaneType::Map;
    app.world_mut().run_system_once(manage_hull_scene).unwrap();
    assert!(!app.world().resource::<HullRuntime>().active);
}

#[test]
fn ship_pane_renders_blocks_and_selects_section() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        InputPlugin,
    ));
    app.init_asset::<Image>();
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<HullPartPreview>();
    app.init_resource::<ActiveUiTheme>();
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();

    let (_ship, hull, _turret, _thruster) = spawn_scripted_ship(app.world_mut());
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();

    // Build the scene from the live section colliders.
    app.world_mut().run_system_once(manage_hull_scene).unwrap();
    {
        let runtime = app.world().resource::<HullRuntime>();
        assert!(runtime.active);
        assert!(runtime.scene_root.is_some(), "scene root spawned");
        assert!(runtime.image.is_some(), "RTT image created");
        assert!(
            runtime.selected.is_some(),
            "a section is selected by default"
        );
    }
    let blocks = app
        .world_mut()
        .query_filtered::<(), With<HullBlock>>()
        .iter(app.world())
        .count();
    assert_eq!(blocks, 3, "one proxy block per live section");

    // Inspecting does not mutate gameplay state: the hull HP is unchanged.
    assert_eq!(app.world().get::<Health>(hull).unwrap().current, 80.0);

    // Cycling the selection with `]` advances to another section. Drive the
    // real input system through `run_system_once` so the pressed edge is not
    // cleared by InputPlugin's PreUpdate pass before the system reads it
    // (`nextstate-input-test-needs-clear-and-two-updates`).
    let before = app.world().resource::<HullRuntime>().selected;
    // Under the command modal over the pane the key is text, not a cycle.
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Commands);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::BracketRight);
    app.world_mut().run_system_once(hull_input).unwrap();
    assert_eq!(
        app.world().resource::<HullRuntime>().selected,
        before,
        "the modal over the pane takes no selection key"
    );
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Interface);
    app.update();
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::BracketRight);
        keys.press(KeyCode::BracketRight);
    }
    app.world_mut().run_system_once(hull_input).unwrap();
    let after = app.world().resource::<HullRuntime>().selected;
    assert!(after.is_some() && after != before, "] cycles the selection");

    // After a lost section left the design and another was rebuilt, `]` and
    // `[` each visit every live section once, each under its own code.
    let (mut app, ship) = thruster_trio_app();
    lose(&mut app, ship, &["thr_a", "thr_c"]);
    app.world_mut().write_message(LostSectionRemoveCommand {
        section: "thr_a".to_string(),
    });
    frames(&mut app);
    dock_to_rebuild(&mut app, ship, "thr_c");
    app.world_mut().write_message(SectionRecoveryCommand {
        section: "thr_c".to_string(),
        ask: RecoveryAskType::Rebuild,
    });
    frames(&mut app);
    let mut live = ["core", "port", "thr_b", "thr_c"].map(|id| live_of(&mut app, ship, id));
    live.sort();
    for key in [KeyCode::BracketRight, KeyCode::BracketLeft] {
        let mut visited = live.map(|_| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(key);
            app.world_mut().run_system_once(hull_input).unwrap();
            let selected = app.world().resource::<HullRuntime>().selected;
            selected.expect("a section is selected")
        });
        let mut codes = visited.map(|section| {
            let code = app.world().get::<SectionCode>(section);
            code.expect("a live section has a code").0.clone()
        });
        visited.sort();
        codes.sort();
        assert_eq!(visited, live, "{key:?} visits each live section once");
        assert_eq!(codes, ["DOCK-1", "HULL-1", "THR-2", "THR-3"]);
    }
}

/// LMB is the blip-SELECT button (the `Button` widget's Primary activation),
/// so it must NOT orbit-drag the camera - a small press-with-motion has to
/// stay a click, not become a drag that slides the blip out from under the
/// cursor. RMB remains the orbit-drag button.
#[test]
fn ship_orbit_drag_is_rmb_only() {
    use bevy::input::mouse::MouseMotion;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        InputPlugin,
    ));
    app.init_asset::<Image>();
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<HullPartPreview>();
    app.init_resource::<ActiveUiTheme>();
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();

    spawn_scripted_ship(app.world_mut());
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    app.world_mut().run_system_once(manage_hull_scene).unwrap();

    let orbit_angles = |app: &mut App| {
        app.world_mut()
            .query_filtered::<&HullOrbit, With<HullCameraMarker>>()
            .single(app.world())
            .map(|o| (o.theta, o.phi))
            .unwrap()
    };
    let before = orbit_angles(&mut app);

    // Hold LMB and sweep the mouse: the camera must not orbit.
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.world_mut().write_message(MouseMotion {
        delta: Vec2::new(60.0, 40.0),
    });
    app.world_mut().run_system_once(hull_input).unwrap();
    assert_eq!(
        orbit_angles(&mut app),
        before,
        "LMB drag must NOT orbit the ship camera (it selects blips)"
    );

    // Hold RMB and sweep the same delta: the camera must orbit.
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(MouseButton::Left);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Right);
    app.world_mut().write_message(MouseMotion {
        delta: Vec2::new(60.0, 40.0),
    });
    app.world_mut().run_system_once(hull_input).unwrap();
    assert_ne!(
        orbit_angles(&mut app),
        before,
        "RMB drag must still orbit the ship camera"
    );
}

/// The Hull view turns as the editor's camera orbits, by the right-button
/// drag: Q, E, R and F pick, roll and mate parts there, so held at the desk
/// they leave the orbit alone.
#[test]
fn the_desk_turn_keys_do_not_turn_the_ship_view() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        InputPlugin,
    ));
    app.init_asset::<Image>();
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<HullPartPreview>();
    app.init_resource::<ActiveUiTheme>();
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();
    spawn_scripted_ship(app.world_mut());
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    app.world_mut().run_system_once(manage_hull_scene).unwrap();
    let before = ship_orbit(&mut app);

    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    for key in [KeyCode::KeyQ, KeyCode::KeyE, KeyCode::KeyR, KeyCode::KeyF] {
        keys.press(key);
    }
    app.world_mut().run_system_once(hull_input).unwrap();

    let after = ship_orbit(&mut app);
    assert_eq!((after.theta, after.phi), (before.theta, before.phi));
}

/// The wheel that zooms the Map leaves the Hull view's zoom alone. The
/// interface pauses `Time<Virtual>`, so the fixed step that ages messages
/// stops, and wheel travel the Hull pane did not read under the Map would
/// zoom it the moment its tab opens. On the Hull tab the wheel zooms only
/// while the pointer is off the side column, which it scrolls.
#[test]
fn the_wheel_zooms_the_ship_view_only_on_its_tab_off_the_side_column() {
    use bevy::input::{
        mouse::{MouseScrollUnit, MouseWheel},
        touch::TouchPhase,
    };

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        InputPlugin,
    ));
    app.init_asset::<Image>();
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<HullPartPreview>();
    app.init_resource::<ActiveUiTheme>();
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();
    app.add_systems(Update, hull_input);
    spawn_scripted_ship(app.world_mut());
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    app.world_mut().run_system_once(manage_hull_scene).unwrap();
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    app.update();
    let before = ship_orbit(&mut app).radius;

    *app.world_mut().resource_mut::<InterfacePaneType>() = InterfacePaneType::Map;
    for _ in 0..4 {
        app.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: 3.0,
            window: Entity::PLACEHOLDER,
            phase: TouchPhase::Moved,
        });
        app.update();
    }
    *app.world_mut().resource_mut::<InterfacePaneType>() = InterfacePaneType::Hull;
    app.update();

    assert_eq!(
        ship_orbit(&mut app).radius,
        before,
        "the Map's wheel must not zoom the Hull view"
    );

    let column = app
        .world_mut()
        .spawn((HullScrollMarker, bevy::picking::hover::Hovered(false)))
        .id();
    let notch = |app: &mut App| {
        app.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: 3.0,
            window: Entity::PLACEHOLDER,
            phase: TouchPhase::Moved,
        });
        app.update();
    };
    notch(&mut app);
    let zoomed = ship_orbit(&mut app).radius;
    assert_ne!(zoomed, before, "off the side column the wheel zooms");

    app.world_mut()
        .entity_mut(column)
        .insert(bevy::picking::hover::Hovered(true));
    notch(&mut app);
    assert_eq!(
        ship_orbit(&mut app).radius,
        zoomed,
        "the wheel over the side column must not zoom the Hull view"
    );
}

/// A rebind owns the key it captures. `T` resets the view, so binding a
/// section to `T` must not reset a turned view on the capture frame, nor
/// while the key is still held after the capture closes. `T` is free of the
/// flight table, so the live panel binds it too.
#[test]
fn a_captured_rebind_key_does_nothing_else() {
    use bevy::input::{
        keyboard::{Key, KeyboardInput},
        ButtonState,
    };

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        InputPlugin,
    ));
    app.init_asset::<Image>();
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<HullPartPreview>();
    app.init_resource::<ActiveUiTheme>();
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();
    app.add_message::<SectionInputBindingChanged>();
    app.add_systems(Update, (apply_hull_rebind, hull_input).chain());
    let (_, _, turret, _) = spawn_scripted_ship(app.world_mut());
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    app.world_mut().run_system_once(manage_hull_scene).unwrap();
    app.update();
    {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.selected = Some(turret);
        runtime.rebinding = Some(turret);
    }
    let turned = HULL_THETA_DEFAULT + 1.0;
    app.world_mut()
        .query_filtered::<&mut HullOrbit, With<HullCameraMarker>>()
        .single_mut(app.world_mut())
        .unwrap()
        .theta = turned;

    // Pressed once and held: the input plugin keeps `T` down across frames.
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::KeyT,
        logical_key: Key::Character("t".into()),
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    for _ in 0..4 {
        app.update();
    }

    assert_eq!(
        app.world()
            .get::<SpaceshipTurretInputBinding>(turret)
            .unwrap()
            .0[0],
        InputSource::Keyboard(KeyCode::KeyT),
        "T bound the section"
    );
    assert_eq!(
        ship_orbit(&mut app).theta,
        turned,
        "and did not reset the view"
    );
}

/// Spawn a player ship whose root is OFF-origin and rotated, with each
/// section's world pose (`GlobalTransform`) deliberately DIFFERENT from its
/// local `Transform`. The orbit recenter reads the LOCAL frame (the scene is
/// built from `Transform`, like the blips), so a regression that read the
/// world frame would retarget to the wrong place - invisible at the origin
/// (`spatial-fixture-off-the-trivial-point`). Returns (hull, turret, thruster);
/// local translations are hull (3,2,-1), turret (9,2,-1), thruster (-3,2,-1),
/// so the centroid is (3,2,-1) and the turret is well off it.
fn spawn_offset_ship(world: &mut World) -> (Entity, Entity, Entity) {
    let root_world = Transform::from_translation(Vec3::new(120.0, -40.0, 75.0))
        .with_rotation(Quat::from_rotation_y(0.8));
    let ship = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            root_world,
            GlobalTransform::from(root_world),
            Name::new("NOVA"),
        ))
        .id();
    // Local Transform is the scene frame; GlobalTransform is the genuinely
    // composed world pose (`root_world * local`), so the two frames are
    // consistent AND clearly distinct - the recenter must read local.
    let section = |name: &str, id: &str, local: Vec3| {
        (
            SectionMarker,
            Name::new(name.to_string()),
            EntityId::new(id.to_string()),
            Transform::from_translation(local),
            GlobalTransform::from(root_world.mul_transform(Transform::from_translation(local))),
            SectionCollider::Cuboid { size: Vec3::ONE },
            ChildOf(ship),
        )
    };
    let hull = world
        .spawn((
            section("Block Hull", "cube_a", Vec3::new(3.0, 2.0, -1.0)),
            HullSectionMarker,
            SectionClass::Hull,
            Health {
                current: 80.0,
                max: 100.0,
            },
        ))
        .id();
    let turret = world
        .spawn((
            section("Bow gun", "cube_b", Vec3::new(9.0, 2.0, -1.0)),
            TurretSectionMarker,
            SectionClass::Turret,
            Health {
                current: 12.0,
                max: 60.0,
            },
            SectionAmmo {
                rounds: 2,
                capacity: 6,
            },
        ))
        .id();
    let thruster = world
        .spawn((
            section("Main drive", "cube_c", Vec3::new(-3.0, 2.0, -1.0)),
            ThrusterSectionMarker,
            SectionClass::Thruster,
            Health {
                current: 100.0,
                max: 100.0,
            },
        ))
        .id();
    (hull, turret, thruster)
}

/// A Hull pane fixture built from [`spawn_offset_ship`], with the scene already
/// managed. Returns the app plus (hull, turret, thruster).
fn offset_ship_app() -> (App, Entity, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        InputPlugin,
    ));
    app.init_asset::<Image>();
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<HullPartPreview>();
    app.init_resource::<ActiveUiTheme>();
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();

    let (hull, turret, thruster) = spawn_offset_ship(app.world_mut());
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    app.world_mut().run_system_once(manage_hull_scene).unwrap();
    (app, hull, turret, thruster)
}

/// A station refit changes the ship while its pane is open: an added section
/// gets a block in the schematic, and the block of a section taken away goes
/// with it. The scene is built once at open, so without the
/// reconcile the new section has a badge but no block, and the old block
/// points at a despawned section. A section of the design taken away leaves a
/// lost block, whose outline is dashed until it is picked.
#[test]
fn an_added_section_gets_a_block_and_a_removed_one_loses_it_while_the_pane_is_open() {
    let (mut app, hull, turret, _thruster) = offset_ship_app();
    let ship = app.world().get::<ChildOf>(hull).unwrap().0;
    let added = app
        .world_mut()
        .spawn((
            SectionMarker,
            Name::new("Added gun"),
            EntityId::new("cube_d"),
            Transform::from_translation(Vec3::new(3.0, 3.0, -1.0)),
            SectionCollider::Cuboid { size: Vec3::ONE },
            ChildOf(ship),
            TurretSectionMarker,
            SectionClass::Turret,
        ))
        .id();
    app.world_mut()
        .entity_mut(ship)
        .insert(ShipDesignSections(vec![DesignSection {
            id: "cube_b".to_string(),
            position: Vec3::new(9.0, 2.0, -1.0),
            rotation: Quat::IDENTITY,
            config: SectionConfig {
                base: BaseSectionConfig::default(),
                kind: SectionKind::Hull(HullSectionConfig::default()),
            },
        }]));
    app.world_mut().entity_mut(turret).despawn();
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    app.world_mut().run_system_once(manage_hull_scene).unwrap();

    let blocks: Vec<Entity> = app
        .world_mut()
        .query::<&HullBlock>()
        .iter(app.world())
        .map(|block| block.section)
        .collect();
    assert!(
        blocks.contains(&added),
        "the added section has a block: {blocks:?}"
    );
    assert!(
        !blocks.contains(&turret),
        "the removed section has no block: {blocks:?}"
    );
    assert_eq!(blocks.len(), 3, "one block per live section: {blocks:?}");

    // The line segments of the outline of each block of one kind.
    fn segments<Block: Component>(app: &mut App) -> Vec<usize> {
        let outlines: Vec<Handle<Mesh>> = app
            .world_mut()
            .query_filtered::<(&ChildOf, &Mesh3d), With<HullBlockOutline>>()
            .iter(app.world())
            .filter(|(parent, _)| app.world().get::<Block>(parent.0).is_some())
            .map(|(_, mesh)| mesh.0.clone())
            .collect();
        let meshes = app.world().resource::<Assets<Mesh>>();
        outlines
            .iter()
            .map(|mesh| meshes.get(mesh).expect("an outline mesh").count_vertices() / 2)
            .collect()
    }
    assert_eq!(
        segments::<HullBlock>(&mut app),
        [12; 3],
        "a live block's outline is its 12 edges"
    );
    assert_eq!(
        segments::<HullLostBlock>(&mut app),
        [60],
        "a one-cell lost block cuts each edge into five dashes"
    );

    // The one lost block's outline: its entity, mesh and material.
    let lost_outline = |app: &mut App| {
        app.world_mut()
            .query_filtered::<(Entity, &ChildOf, &Mesh3d, &MeshMaterial3d<StandardMaterial>), With<HullBlockOutline>>()
            .iter(app.world())
            .find(|(_, parent, ..)| app.world().get::<HullLostBlock>(parent.0).is_some())
            .map(|(outline, _, mesh, material)| (outline, mesh.0.clone(), material.0.clone()))
            .expect("the lost block has an outline")
    };
    let (outline, ..) = lost_outline(&mut app);
    app.world_mut().resource_mut::<HullRuntime>().selected_lost = Some("cube_b".to_string());
    app.world_mut().run_system_once(update_hull_blocks).unwrap();
    let runtime = app.world().resource::<HullRuntime>();
    let picked = (
        outline,
        runtime.edge_mesh.clone().expect("the solid edges"),
        runtime
            .mat_outline_selected
            .clone()
            .expect("the selected outline"),
    );
    assert_eq!(
        lost_outline(&mut app),
        picked,
        "a picked lost block keeps its outline, solid and selected"
    );

    app.world_mut().resource_mut::<HullRuntime>().selected_lost = None;
    app.world_mut().run_system_once(update_hull_blocks).unwrap();
    assert_eq!(
        segments::<HullLostBlock>(&mut app),
        [60],
        "unpicked, the outline is dashed again"
    );
}

fn ship_orbit(app: &mut App) -> HullOrbit {
    app.world_mut()
        .query_filtered::<&HullOrbit, With<HullCameraMarker>>()
        .single(app.world())
        .unwrap()
        .clone()
}

/// Advance the real clock and drive the camera `frames` times, so the
/// exponential center ease actually integrates over real time.
fn drive_frames(app: &mut App, frames: usize, dt: f32) {
    // The first real update only starts the clock, with a zero delta.
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .update_with_duration(std::time::Duration::ZERO);
    for _ in 0..frames {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(std::time::Duration::from_secs_f32(dt));
        app.world_mut().run_system_once(drive_hull_camera).unwrap();
    }
}

/// Selecting a non-default section retargets the orbit center to that section's
/// LOCAL position, and `drive_hull_camera` eases the live center onto it; a
/// picked lost section does the same at its design pose. The
/// pane still OPENS framed on the whole-ship centroid. Fails if the ease is a
/// no-op (`test-the-wiring-system-not-just-its-pure-helpers`).
#[test]
fn ship_orbit_recenters_on_selected_section() {
    let (mut app, _hull, turret, thruster) = offset_ship_app();

    let centroid = Vec3::new(3.0, 2.0, -1.0);
    let orbit = ship_orbit(&mut app);
    assert!(
        orbit.center.abs_diff_eq(centroid, 1e-4) && orbit.center_target.abs_diff_eq(centroid, 1e-4),
        "app opens framed on the whole-ship centroid, not a section"
    );

    // Idling with no selection change must NOT drift off the whole-ship view
    // (the default selection is treated as already centered at home).
    app.world_mut().run_system_once(hull_input).unwrap();
    drive_frames(&mut app, 30, 1.0 / 60.0);
    let orbit = ship_orbit(&mut app);
    assert!(
        orbit.center.abs_diff_eq(centroid, 1e-3),
        "no selection change keeps the center on the whole-ship centroid, got {:?}",
        orbit.center
    );

    // Select the turret and reconcile: the center RETARGETS to the turret's
    // LOCAL translation (9,2,-1), not its world pose.
    let turret_local = Vec3::new(9.0, 2.0, -1.0);
    app.world_mut().resource_mut::<HullRuntime>().selected = Some(turret);
    app.world_mut().run_system_once(hull_input).unwrap();
    let orbit = ship_orbit(&mut app);
    assert_eq!(
        orbit.centered_on,
        Some(HullPickType::Live(turret)),
        "reconcile records the new selection"
    );
    assert!(
        orbit.center_target.abs_diff_eq(turret_local, 1e-4),
        "center_target follows the selected section's LOCAL position, got {:?}",
        orbit.center_target
    );
    // The eased center has not jumped yet - it must be driven there over frames.
    assert!(
        orbit.center.abs_diff_eq(centroid, 1e-3),
        "center does not snap on selection; it eases"
    );

    // Drive the camera: the live center converges onto the target and leaves
    // the centroid behind. This is the assertion that fails if the ease no-ops.
    drive_frames(&mut app, 60, 1.0 / 60.0);
    let orbit = ship_orbit(&mut app);
    assert!(
        orbit.center.abs_diff_eq(turret_local, 1e-2),
        "eased center reaches the selected section, got {:?}",
        orbit.center
    );
    assert!(
        orbit.center.distance(centroid) > 1.0,
        "eased center actually moved off the centroid (ease is not a no-op)"
    );

    // Lose the drive and pick it by its design section id: the center
    // retargets to its design pose as a live pick does, and the zoom stays.
    let drive_local = Vec3::new(-3.0, 2.0, -1.0);
    let ship = app.world().get::<ChildOf>(thruster).unwrap().0;
    app.world_mut()
        .entity_mut(ship)
        .insert(ShipDesignSections(vec![DesignSection {
            id: "cube_c".to_string(),
            position: drive_local,
            rotation: Quat::IDENTITY,
            config: SectionConfig {
                base: BaseSectionConfig::default(),
                kind: SectionKind::Hull(HullSectionConfig::default()),
            },
        }]));
    app.world_mut().entity_mut(thruster).despawn();
    app.world_mut().run_system_once(manage_hull_scene).unwrap();
    {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.selected = None;
        runtime.selected_lost = Some("cube_c".to_string());
    }
    let radius = ship_orbit(&mut app).radius;
    app.world_mut().run_system_once(hull_input).unwrap();
    let orbit = ship_orbit(&mut app);
    assert_eq!(
        orbit.centered_on,
        Some(HullPickType::Lost("cube_c".to_string()))
    );
    assert!(
        orbit.center_target.abs_diff_eq(drive_local, 1e-4),
        "a lost pick retargets to its design pose, got {:?}",
        orbit.center_target
    );
    drive_frames(&mut app, 60, 1.0 / 60.0);
    let orbit = ship_orbit(&mut app);
    assert!(
        orbit.center.abs_diff_eq(drive_local, 1e-2),
        "eased center reaches the lost section, got {:?}",
        orbit.center
    );
    assert_eq!(orbit.radius, radius, "a lost pick does not zoom");
}

/// Selecting a section with no `ShipInventory` on the player ship (mid
/// transition, same window `update_hull_panel` already guards) must not panic
/// a `single().expect(..)` on the missing inventory; it treats stock as empty
/// and starts the draft at All once the inventory arrives.
#[test]
fn ship_input_selection_repair_reset_survives_a_missing_player_inventory() {
    let items = test_items();
    let (mut app, hull, _turret, _thruster) = offset_ship_app();
    let ship = app
        .world_mut()
        .query_filtered::<Entity, With<SpaceshipRootMarker>>()
        .single(app.world())
        .unwrap();
    app.world_mut().entity_mut(ship).remove::<ShipInventory>();

    app.world_mut().resource_mut::<HullRuntime>().selected = Some(hull);
    app.world_mut().run_system_once(hull_input).unwrap();

    let runtime = app.world().resource::<HullRuntime>();
    assert_eq!(runtime.repair_target, None);
    assert_eq!(
        runtime.requested_plates,
        Some(0),
        "no inventory means no plates to request, not a panic"
    );

    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &items,
        400_000,
        [(ItemDesignId::from("base/HullPlate"), 10)],
    ));
    app.world_mut().run_system_once(hull_input).unwrap();
    let runtime = app.world().resource::<HullRuntime>();
    assert_eq!(runtime.repair_target, Some(hull));
    assert_eq!(
        runtime.requested_plates,
        Some(1),
        "20 missing HP at 20 HP a plate"
    );
}

/// `T` re-frames the whole ship (center home, default angles and the opening
/// zoom) and the reframe STICKS: the selection reconcile does not chase the still-selected section
/// back on the next frame.
#[test]
fn ship_reset_reframes_whole_ship_and_sticks() {
    let (mut app, _hull, turret, _thruster) = offset_ship_app();
    let centroid = Vec3::new(3.0, 2.0, -1.0);
    let turret_local = Vec3::new(9.0, 2.0, -1.0);

    // Select the turret and ease the center onto it.
    app.world_mut().resource_mut::<HullRuntime>().selected = Some(turret);
    app.world_mut().run_system_once(hull_input).unwrap();
    drive_frames(&mut app, 60, 1.0 / 60.0);
    assert!(
        ship_orbit(&mut app).center.abs_diff_eq(turret_local, 1e-2),
        "precondition: center is on the turret before reset"
    );

    // Nudge the angles and the zoom off the opening view so T's reset of
    // both is observable too.
    let opening_radius = ship_orbit(&mut app).radius;
    {
        let mut orbit = app
            .world_mut()
            .query_filtered::<&mut HullOrbit, With<HullCameraMarker>>()
            .single_mut(app.world_mut())
            .unwrap();
        orbit.theta += 0.5;
        orbit.phi = 0.3;
        orbit.radius = opening_radius * 0.5;
    }

    // Press T: retarget home, reset angles, and consume the selection.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyT);
    app.world_mut().run_system_once(hull_input).unwrap();
    let orbit = ship_orbit(&mut app);
    assert!(
        orbit.center_target.abs_diff_eq(centroid, 1e-4),
        "T retargets the center to the whole-ship centroid, got {:?}",
        orbit.center_target
    );
    assert_eq!(
        orbit.centered_on,
        Some(HullPickType::Live(turret)),
        "T consumes the selection so the reframe is not chased back"
    );
    assert!(
        (orbit.theta - HULL_THETA_DEFAULT).abs() < 1e-4
            && (orbit.phi - HULL_PHI_DEFAULT).abs() < 1e-4,
        "T restores the default orbit angles"
    );
    assert!(
        (orbit.radius - opening_radius).abs() < 1e-4,
        "T restores the opening zoom, got {} want {opening_radius}",
        orbit.radius
    );

    // Release T and reconcile again with the turret STILL selected: the center
    // target must stay home, not snap back to the turret.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyT);
    app.world_mut().run_system_once(hull_input).unwrap();
    drive_frames(&mut app, 60, 1.0 / 60.0);
    let orbit = ship_orbit(&mut app);
    assert!(
        orbit.center_target.abs_diff_eq(centroid, 1e-4),
        "the whole-ship reframe STICKS while the section stays selected"
    );
    assert!(
        orbit.center.abs_diff_eq(centroid, 1e-2),
        "the eased center settles back on the centroid, got {:?}",
        orbit.center
    );
}

/// A bare [`HullSectionView`] for the pure-helper tests.
fn view_fixture(kind: SectionClass, health: Option<Health>) -> HullSectionView {
    HullSectionView {
        repair_rule: ("base/HullPlate".into(), 20.0, 4.0),
        entity: Entity::PLACEHOLDER,
        code: "PDC-1".to_string(),
        kind,
        name: "Bow gun".to_string(),
        local: Transform::default(),
        half_extents: Vec3::ONE,
        mass: 8.0,
        link_points: Vec::new(),
        health,
        bindings: None,
        main_drive: false,
        inactive: false,
        zero_health: false,
        disabled: false,
    }
}

#[test]
fn mate_overlay_is_derived_from_live_section_link_points() {
    let mut left = view_fixture(SectionClass::Hull, None);
    left.link_points = unit_cube_link_points();
    let mut right = view_fixture(SectionClass::Hull, None);
    right.local.translation = Vec3::X;
    right.link_points = unit_cube_link_points();

    assert!(mate_edges_mesh(&[left.clone(), right.clone()]).is_some());
    left.link_points.clear();
    right.link_points.clear();
    assert!(mate_edges_mesh(&[left, right]).is_none());
}

#[test]
fn block_fill_follows_health_tone() {
    // The block FILL names the section's health, not its family: a critical
    // turret differs from a healthy one and shares one fill handle with a
    // critical thruster. The hull is fainter, so it is not the one compared;
    // a damaged or critical plate is denser than a healthy one.
    // A theme switch repaints the open view's fills in place, both ways.
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, AssetPlugin::default()));
    app.init_asset::<Image>();
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<ActiveUiTheme>();
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);

    // Off-origin root (spatial-fixture-off-the-trivial-point).
    let ship_world = Vec3::new(500.0, -200.0, 900.0);
    let ship = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            Transform::from_translation(ship_world),
            GlobalTransform::from(Transform::from_translation(ship_world)),
            Name::new("NOVA"),
        ))
        .id();
    let section = |name: &str, id: &str, offset: Vec3| {
        (
            SectionMarker,
            Name::new(name.to_string()),
            EntityId::new(id.to_string()),
            Transform::from_translation(offset),
            GlobalTransform::from(Transform::from_translation(ship_world + offset)),
            SectionCollider::Cuboid { size: Vec3::ONE },
            ChildOf(ship),
        )
    };
    let thruster = app
        .world_mut()
        .spawn((
            section("Block Drive", "cube_a", Vec3::ZERO),
            ThrusterSectionMarker,
            SectionClass::Thruster,
            // 20/100 = critical.
            Health {
                current: 20.0,
                max: 100.0,
            },
        ))
        .id();
    let turret = app
        .world_mut()
        .spawn((
            section("Bow gun", "cube_b", Vec3::new(3.0, 0.0, 0.0)),
            TurretSectionMarker,
            SectionClass::Turret,
            // 12/60 = critical.
            Health {
                current: 12.0,
                max: 60.0,
            },
            SectionAmmo {
                rounds: 2,
                capacity: 6,
            },
        ))
        .id();
    let healthy_turret = app
        .world_mut()
        .spawn((
            section("Stern gun", "cube_c", Vec3::new(-3.0, 0.0, 0.0)),
            TurretSectionMarker,
            SectionClass::Turret,
            Health {
                current: 60.0,
                max: 60.0,
            },
            SectionAmmo {
                rounds: 6,
                capacity: 6,
            },
        ))
        .id();
    let damaged_plate = app
        .world_mut()
        .spawn((
            section("Keel plate", "cube_d", Vec3::new(0.0, 3.0, 0.0)),
            HullSectionMarker,
            SectionClass::Hull,
            Health {
                current: 50.0,
                max: 100.0,
            },
        ))
        .id();
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    // Scheduled, not run once: the repaint reads the theme's change tick.
    app.add_systems(Update, manage_hull_scene);
    app.update();

    let fill_of = |app: &mut App, sect: Entity| -> Handle<StandardMaterial> {
        app.world_mut()
            .query::<(&HullBlock, &MeshMaterial3d<StandardMaterial>)>()
            .iter(app.world())
            .find(|(b, _)| b.section == sect)
            .map(|(_, m)| m.0.clone())
            .expect("block fill for section")
    };
    let turret_fill = fill_of(&mut app, turret);
    assert_ne!(
        turret_fill,
        fill_of(&mut app, healthy_turret),
        "a critical turret's fill is not a healthy turret's",
    );
    assert_eq!(
        turret_fill,
        fill_of(&mut app, thruster),
        "a critical turret's fill is the SAME handle as a critical thruster's",
    );

    let color_of = |app: &App, handle: &Handle<StandardMaterial>| {
        app.world()
            .resource::<Assets<StandardMaterial>>()
            .get(handle)
            .expect("a Hull material")
            .base_color
    };
    let healthy_fill = fill_of(&mut app, healthy_turret);
    let healthy_block = app.world().resource::<HullRuntime>().blocks[&healthy_turret];
    let alpha = SectionIconType::Weapon.block_alpha();
    let plate_fill = fill_of(&mut app, damaged_plate);
    for (family, tone, want) in [
        (SectionIconType::Hull, UiColorType::Text, 0.22),
        (SectionIconType::Hull, UiColorType::Accent, 0.35),
        (SectionIconType::Hull, UiColorType::Danger, 0.35),
        (SectionIconType::Hull, UiColorType::TextMuted, 0.22),
        (SectionIconType::Weapon, UiColorType::Accent, 0.5),
        (SectionIconType::Weapon, UiColorType::Danger, 0.5),
    ] {
        assert_eq!(
            block_fill_alpha(family, tone),
            want,
            "{family:?} in {tone:?}"
        );
    }
    for id in [PHOSPHOR_THEME_ID, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID] {
        let theme = resolve_theme(id, &base_ui_themes()).expect("a base theme");
        app.insert_resource(theme.clone());
        app.update();

        let runtime = app.world().resource::<HullRuntime>();
        assert_eq!(
            runtime.blocks[&healthy_turret], healthy_block,
            "{id}: a theme switch keeps the blocks"
        );
        let lost = runtime.mat_lost.clone().expect("the lost fill");
        let station = runtime.mat_station.clone().expect("the station outline");
        assert_eq!(
            fill_of(&mut app, healthy_turret),
            healthy_fill,
            "{id}: the block keeps its material"
        );
        assert_eq!(
            color_of(&app, &healthy_fill),
            theme.color_alpha(UiColorType::Text, alpha),
            "{id}: a healthy fill is the theme's Text"
        );
        assert_eq!(
            color_of(&app, &plate_fill),
            theme.color_alpha(UiColorType::Accent, 0.35),
            "{id}: a damaged hull plate wears the denser fill"
        );
        assert_eq!(
            color_of(&app, &turret_fill),
            theme.color_alpha(UiColorType::Danger, alpha),
            "{id}: a critical fill is the theme's Danger"
        );
        assert_eq!(
            color_of(&app, &station),
            theme.color_alpha(UiColorType::TextSecondary, 0.45),
            "{id}: the station outline follows the theme"
        );
        assert_eq!(
            color_of(&app, &lost),
            theme.color_alpha(UiColorType::Shadow, 0.5),
            "{id}: a lost fill is translucent Shadow"
        );
    }
}

/// While a part is held, the block it aims at wears an opaque fill and an
/// opaque plate sits on the face it mounts on; every other block stays
/// translucent. With the part put down, the aimed block goes back to its
/// translucent fill and the plate hides.
#[test]
fn a_held_part_draws_its_target_block_and_face_opaque() {
    let (mut app, hull, turret, _thruster) = offset_ship_app();
    app.world_mut().init_resource::<HullPlacementPreview>();
    app.world_mut()
        .insert_resource(HeldPart(Some("pdc".to_string())));
    *app.world_mut().resource_mut::<HullPlacementPreview>() = HullPlacementPreview {
        hovered: Some(hull),
        hovered_lost: None,
        placement: Some(HullPlacement {
            section: "cube_a".to_string(),
            point: "east".to_string(),
            prototype: "pdc".to_string(),
            mount: MountPose::default(),
            pose: None,
            anchor: Vec3::new(3.5, 2.0, -1.0),
            normal: Vec3::X,
            verdict: Ok(String::new()),
            payment: None,
        }),
    };
    app.world_mut()
        .run_system_once(sync_hull_target_face)
        .unwrap();

    let fill_of = |app: &mut App, section: Entity| {
        app.world_mut()
            .query::<(&HullBlock, &MeshMaterial3d<StandardMaterial>)>()
            .iter(app.world())
            .find(|(block, _)| block.section == section)
            .map(|(_, material)| material.0.clone())
            .expect("a block per section")
    };
    let alpha_mode = |app: &App, handle: &Handle<StandardMaterial>| {
        app.world()
            .resource::<Assets<StandardMaterial>>()
            .get(handle)
            .expect("the fill is loaded")
            .alpha_mode
    };
    let face = |app: &mut App| {
        app.world_mut()
            .query_filtered::<(&Transform, &Visibility), With<HullTargetFace>>()
            .single(app.world())
            .map(|(pose, visibility)| (*pose, *visibility))
            .expect("one target face plate")
    };

    let hull_fill = fill_of(&mut app, hull);
    assert_eq!(alpha_mode(&app, &hull_fill), AlphaMode::Opaque);
    let turret_fill = fill_of(&mut app, turret);
    assert_eq!(alpha_mode(&app, &turret_fill), AlphaMode::Blend);
    let (pose, visibility) = face(&mut app);
    assert_eq!(visibility, Visibility::Inherited, "the plate shows");
    // The hull's unit block, east face: flush on the fill, half a plate out.
    let east = 3.0 + (HULL_BLOCK_FILL_SCALE + 0.04) * 0.5;
    assert!(
        pose.translation.distance(Vec3::new(east, 2.0, -1.0)) < 1e-4,
        "the plate is on the east face: {pose:?}"
    );
    assert!(pose.scale.x < 0.1 && pose.scale.y > 0.8 && pose.scale.z > 0.8);

    // A turned block: its local -Z faces ship-local +X.
    let turned = Transform::from_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
    let plate = target_face_pose(turned, Vec3::new(1.0, 1.0, 2.0), Vec3::X);
    assert!(
        plate
            .translation
            .distance(Vec3::X * (2.0 * HULL_BLOCK_FILL_SCALE + 0.04) * 0.5)
            < 1e-4,
        "the plate is on the turned block's long axis: {plate:?}"
    );

    app.world_mut().insert_resource(HeldPart(None));
    app.world_mut()
        .run_system_once(sync_hull_target_face)
        .unwrap();
    let hull_fill = fill_of(&mut app, hull);
    assert_eq!(alpha_mode(&app, &hull_fill), AlphaMode::Blend);
    assert_eq!(face(&mut app).1, Visibility::Hidden, "the plate hides");
}

/// While a delete of the selection is refused as a split, the blocks of the
/// sections that would come off the dock wear the Danger fill and every other
/// block keeps its tone fill. The frame the verdict clears, the cut-off
/// blocks go back to their tone fill.
#[test]
fn a_split_delete_paints_the_cut_off_blocks_danger_and_restores_them() {
    let (mut app, hull, turret, _thruster) = offset_ship_app();
    app.world_mut().init_resource::<HullPlacementPreview>();
    let fill_of = |app: &mut App, section: Entity| {
        app.world_mut()
            .query::<(&HullBlock, &MeshMaterial3d<StandardMaterial>)>()
            .iter(app.world())
            .find(|(block, _)| block.section == section)
            .map(|(_, material)| material.0.clone())
            .expect("a block per section")
    };
    let turret_tone = fill_of(&mut app, turret);
    let hull_tone = fill_of(&mut app, hull);
    let danger = app
        .world()
        .resource::<HullRuntime>()
        .mat_fill_severed
        .clone()
        .expect("the scene built the severed fill");
    assert_ne!(turret_tone, danger, "the tone fill is not the Danger fill");

    app.world_mut().resource_mut::<HullRuntime>().delete_verdict =
        Some(Err(SectionDeleteRefusal {
            gate: VerbGate::Disabled,
            reason: "Splits ship".to_string(),
            parts: Default::default(),
            severed: vec![turret],
        }));
    app.world_mut()
        .run_system_once(sync_hull_target_face)
        .unwrap();
    assert_eq!(
        fill_of(&mut app, turret),
        danger,
        "the cut-off block wears the Danger fill"
    );
    assert_eq!(
        fill_of(&mut app, hull),
        hull_tone,
        "a block that keeps the dock keeps its tone fill"
    );

    app.world_mut().resource_mut::<HullRuntime>().delete_verdict =
        Some(Ok(std::collections::BTreeMap::new()));
    app.world_mut()
        .run_system_once(sync_hull_target_face)
        .unwrap();
    assert_eq!(
        fill_of(&mut app, turret),
        turret_tone,
        "the verdict cleared: the block is back on its tone fill"
    );
}

#[test]
fn badge_shows_family_icon_status_pip_and_code() {
    // A section badge is its family icon, a pip in its status colour and a
    // code label; HP and ammo live in the section panel.
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<Font>();

    let viewport = app.world_mut().spawn_empty().id();
    // 12/60 = 20% -> critical.
    let view = view_fixture(
        SectionClass::Turret,
        Some(Health {
            current: 12.0,
            max: 60.0,
        }),
    );
    let blip = app
        .world_mut()
        .run_system_once(move |mut commands: Commands| {
            spawn_hull_blip(&mut commands, viewport, &view, &InterfaceIcons::blank())
        })
        .unwrap();

    let children: Vec<Entity> = app
        .world()
        .get::<Children>(blip)
        .expect("the badge has children")
        .iter()
        .collect();
    let tint = children
        .iter()
        .find_map(|child| app.world().get::<ThemedImageTint>(*child))
        .expect("the badge shows its family icon");
    assert_eq!(
        tint.color,
        UiColorType::Danger,
        "a turret wears the weapon tint"
    );
    let pip = children
        .iter()
        .filter(|child| app.world().get::<HullStatusPip>(**child).is_some())
        .find_map(|child| app.world().get::<ThemedFill>(*child))
        .expect("the badge has a status pip");
    assert_eq!(
        pip.color,
        UiColorType::Danger,
        "a critical section's pip reads danger"
    );

    let texts: Vec<String> = app
        .world_mut()
        .query::<&Text>()
        .iter(app.world())
        .map(|text| text.0.clone())
        .collect();
    assert_eq!(
        texts,
        vec!["PDC-1".to_string()],
        "the label carries only the code"
    );

    // The pip's fill, its ring and the icon's tint of one badge.
    let paint_of = |app: &App, badge: Entity| {
        let children = app.world().get::<Children>(badge).expect("badge children");
        let pip = children
            .iter()
            .find(|child| app.world().get::<HullStatusPip>(*child).is_some())
            .expect("the badge has a status pip");
        let ring = app.world().get::<ThemedBorder>(pip).expect("a pip ring");
        (
            app.world()
                .get::<ThemedFill>(pip)
                .expect("a pip fill")
                .color,
            (ring.color, ring.alpha),
            children
                .iter()
                .find_map(|child| app.world().get::<ThemedImageTint>(child))
                .expect("the family icon")
                .color,
        )
    };
    let (_, (_, critical_ring), _) = paint_of(&app, blip);
    assert_eq!(critical_ring, 0.0, "a critical pip has no ring");

    let mut neutralized = view_fixture(SectionClass::Turret, None);
    neutralized.zero_health = true;
    let lost = HullLostBlock {
        section: "bow_gun".to_string(),
        code: "PDC-2".to_string(),
        family: SectionIconType::Weapon,
        local: Transform::default(),
        half_extents: Vec3::ONE,
    };
    let badges = app
        .world_mut()
        .run_system_once(move |mut commands: Commands| {
            let icons = InterfaceIcons::blank();
            [
                spawn_hull_blip(&mut commands, viewport, &neutralized, &icons),
                spawn_lost_blip(&mut commands, viewport, &lost, &icons),
            ]
        })
        .unwrap();
    for badge in badges {
        assert_eq!(
            paint_of(&app, badge),
            (
                UiColorType::Shadow,
                (UiColorType::Highlight, 0.7),
                UiColorType::TextSecondary
            ),
            "a neutralized or lost badge is dark, ringed and muted"
        );
    }
}

#[test]
fn docking_and_mining_sections_have_distinct_legend_icons() {
    let docking = SectionIconType::of(SectionClass::Docking);
    let mining = SectionIconType::of(SectionClass::Mining);
    let intake = SectionIconType::of(SectionClass::CargoIntake);
    assert_ne!(docking, mining);
    assert_ne!(mining, SectionIconType::of(SectionClass::Hull));
    assert_ne!(intake, SectionIconType::of(SectionClass::Hull));
    assert_eq!(docking.label(), "Docking");
    assert_eq!(mining.label(), "Mining");
    assert_eq!(intake.label(), "Cargo Intake");
    assert!(SectionIconType::ALL.contains(&docking));
    assert!(SectionIconType::ALL.contains(&mining));
    assert!(SectionIconType::ALL.contains(&intake));
}

#[test]
fn unknown_health_reads_nominal() {
    // A section with no `Health` reads nominal (green), never a misleading
    // damaged state; `status`/`status_color` drive the badge pip and the
    // panel condition bar.
    let unknown = view_fixture(SectionClass::Thruster, None);
    assert_eq!(unknown.status(), "nominal");
    assert_eq!(unknown.status_color(), UiColorType::Nominal);
}

#[test]
fn panel_action_state_gates_repair() {
    let hp = |current, max| Some(Health { current, max });

    // Damaged hull with plates: repairable.
    let hull = view_fixture(SectionClass::Hull, hp(80.0, 100.0));
    assert!(
        panel_action_state(&hull, 1, 12).repair_enabled,
        "a damaged hull with plates is repairable"
    );

    // No plates: refused.
    assert!(!panel_action_state(&hull, 1, 0).repair_enabled);

    // Full integrity refuses regardless of stock.
    let full = view_fixture(SectionClass::Hull, hp(100.0, 100.0));
    assert!(!panel_action_state(&full, 1, 0).repair_enabled);

    // Damaged turret with plates: repairable up to All, refused past it.
    let turret = view_fixture(SectionClass::Turret, hp(12.0, 60.0));
    assert!(
        panel_action_state(&turret, 1, 12).repair_enabled,
        "a damaged turret with plates is repairable"
    );
    assert!(panel_action_state(&turret, 2, 12).repair_enabled);
    let all = plate_repair_limit(
        turret.health.as_ref(),
        turret.disabled,
        12,
        turret.repair_rule.1,
    );
    assert_eq!(all, 3, "All is the affordable missing-integrity limit");
    assert!(panel_action_state(&turret, all, 12).repair_enabled);
    assert!(!panel_action_state(&turret, 4, 12).repair_enabled);

    // Destroyed at 0 HP, or disabled by a collapse with HP left.
    let dead = view_fixture(SectionClass::Turret, hp(0.0, 60.0));
    assert!(!panel_action_state(&dead, 1, 12).repair_enabled);
    let mut collapsed = view_fixture(SectionClass::Turret, hp(30.0, 60.0));
    collapsed.disabled = true;
    assert!(!panel_action_state(&collapsed, 1, 12).repair_enabled);

    // A section with no health at all refuses.
    let ghost = view_fixture(SectionClass::Turret, None);
    assert!(!panel_action_state(&ghost, 1, 12).repair_enabled);
}

#[test]
fn panel_buttons_raise_section_repair_command() {
    // Each button's `Activate` observer routes a SectionRecoveryCommand for the
    // selected section, or arms a rebind, and the button clicks once - but only
    // when the panel marked that action enabled, which it shows as
    // `InteractionDisabled`. A disabled press stays silent. Pins every button
    // entry point at its own boundary
    // (`pin-each-caller-not-just-shared-core`).
    // A world trigger leaves the observers' commands queued, so each cue check
    // flushes first; a silent check without the flush would pass vacuously.
    let items = test_items();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, AssetPlugin::default()));
    app.insert_state(PauseStates::Interface);
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();
    // A scheduled handler keeps one reader cursor, so a spent repair is never
    // replayed by a later step.
    app.add_systems(Update, apply_hull_recovery_commands);
    hear_ui_cues(&mut app);
    let (ship, hull, turret, _thruster) = spawn_scripted_ship(app.world_mut());
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();

    // --- Repair button on the hull (starts at 80/100). ---
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &items,
        400_000,
        [(ItemDesignId::from("base/HullPlate"), 1)],
    ));
    let repair = app
        .world_mut()
        .spawn((
            HullPanelButton::Repair,
            Button,
            ButtonCueType::Owned,
            InteractionDisabled,
        ))
        .observe(on_hull_repair_button)
        .id();
    {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.selected = Some(hull);
        runtime.repair_target = Some(hull);
        runtime.requested_plates = Some(1);
        runtime.panel_repair_enabled = false;
    }
    app.world_mut().trigger(Activate { entity: repair });
    app.update();
    assert!(
        app.world().get::<ShipRepairJobs>(ship).is_none(),
        "a disabled repair button writes no command",
    );
    app.world_mut().flush();
    assert!(
        take_cues(&mut app).is_empty(),
        "a disabled repair stays silent"
    );

    app.world_mut()
        .resource_mut::<HullRuntime>()
        .panel_repair_enabled = true;
    app.world_mut()
        .entity_mut(repair)
        .remove::<InteractionDisabled>();
    app.world_mut().trigger(Activate { entity: repair });
    app.update();
    assert!(
        app.world()
            .get::<ShipRepairJobs>(ship)
            .is_some_and(|jobs| jobs.0.iter().any(|job| job.entity() == Some(hull))),
        "an enabled repair button routes through the SectionRecoveryCommand stream",
    );
    app.world_mut().flush();
    assert_eq!(take_cues(&mut app), [UiSfx::MenuSelect]);

    // --- Rebind button on the turret, the caller that arms a capture. ---
    let rebind = app
        .world_mut()
        .spawn((HullPanelButton::Rebind, Button, InteractionDisabled))
        .observe(on_hull_rebind_button)
        .id();
    app.world_mut().resource_mut::<HullRuntime>().selected = Some(turret);

    app.world_mut().trigger(Activate { entity: rebind });
    assert_eq!(
        app.world().resource::<HullRuntime>().rebinding,
        None,
        "a disabled rebind button arms nothing",
    );
    app.world_mut().flush();
    assert!(
        take_cues(&mut app).is_empty(),
        "a disabled rebind stays silent"
    );

    app.world_mut()
        .resource_mut::<HullRuntime>()
        .panel_rebind_enabled = true;
    app.world_mut()
        .entity_mut(rebind)
        .remove::<InteractionDisabled>();
    app.world_mut().trigger(Activate { entity: rebind });
    assert_eq!(
        app.world().resource::<HullRuntime>().rebinding,
        Some(turret),
        "an enabled rebind button arms a capture on the selection",
    );
    app.world_mut().flush();
    assert_eq!(take_cues(&mut app), [UiSfx::MenuSelect]);
}

/// A refused delete wears its refusal's gate on the Delete button, with its
/// cause as the tooltip, and neither a click on it nor the Delete key raises
/// a command. Away from a refit the gate hides the Salvage block. An allowed
/// delete readies the button and clears the tooltip, and the click and the
/// key each raise one command for the selection.
#[test]
fn a_refused_delete_gates_the_button_and_raises_nothing() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        InputPlugin,
    ));
    app.init_asset::<Font>();
    app.init_asset::<Image>();
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<HullPartPreview>();
    app.init_resource::<ActiveUiTheme>();
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);
    app.insert_resource(InterfaceIcons::blank());
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();
    app.add_message::<LostSectionRemoveCommand>();
    app.add_systems(Update, update_hull_panel);
    let (_, _, turret, _) = spawn_scripted_ship(app.world_mut());
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    let root = app.world_mut().spawn_empty().id();
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            commands
                .entity(root)
                .with_children(|parent| spawn_ship_panel(parent, &InterfaceIcons::blank()));
        })
        .unwrap();
    let delete = app
        .world_mut()
        .query::<(Entity, &HullPanelButton)>()
        .iter(app.world())
        .find(|(_, button)| **button == HullPanelButton::Delete)
        .map(|(entity, _)| entity)
        .expect("delete button");
    let commands = |app: &mut App| -> Vec<Entity> {
        app.world_mut()
            .resource_mut::<Messages<SectionDeleteCommand>>()
            .drain()
            .map(|command| command.target)
            .collect()
    };
    let press_delete = |app: &mut App| {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Delete);
        keys.press(KeyCode::Delete);
        app.world_mut().run_system_once(hull_input).unwrap();
    };

    let salvage_display = |app: &mut App| {
        app.world_mut()
            .query_filtered::<(&HullPanelField, &Node), Without<Text>>()
            .iter(app.world())
            .find(|(field, _)| **field == HullPanelField::Salvage)
            .map(|(_, node)| node.display)
            .expect("salvage block")
    };
    let refuse = |app: &mut App, gate: VerbGate, reason: &str| {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.active = true;
        runtime.selected = Some(turret);
        runtime.delete_verdict = Some(Err(SectionDeleteRefusal {
            gate,
            reason: reason.to_string(),
            parts: Default::default(),
            severed: Vec::new(),
        }));
    };
    let tooltip = |app: &App| app.world().get::<Tooltip>(delete).map(|tip| tip.0.clone());
    refuse(&mut app, VerbGate::Disabled, "Docked port");
    app.update();
    assert_eq!(
        app.world().get::<VerbGate>(delete),
        Some(&VerbGate::Disabled),
        "a refused delete disables the button"
    );
    assert_eq!(tooltip(&app).as_deref(), Some("Docked port"));
    assert_eq!(salvage_display(&mut app), Display::Flex);
    app.world_mut().trigger(Activate { entity: delete });
    app.world_mut().flush();
    assert!(
        commands(&mut app).is_empty(),
        "a click on the muted Delete raises nothing"
    );
    press_delete(&mut app);
    assert!(
        commands(&mut app).is_empty(),
        "the refused key raises nothing"
    );

    refuse(&mut app, VerbGate::Hidden, "");
    app.update();
    assert_eq!(
        salvage_display(&mut app),
        Display::None,
        "away from a refit the Salvage block takes no space"
    );

    app.world_mut().resource_mut::<HullRuntime>().delete_verdict =
        Some(Ok(std::collections::BTreeMap::new()));
    app.update();
    assert_eq!(
        app.world().get::<VerbGate>(delete),
        Some(&VerbGate::Ready),
        "an allowed delete readies the button"
    );
    assert_eq!(tooltip(&app).as_deref(), Some(""));
    assert_eq!(salvage_display(&mut app), Display::Flex);
    app.world_mut().trigger(Activate { entity: delete });
    app.world_mut().flush();
    assert_eq!(
        commands(&mut app),
        [turret],
        "the enabled button raises one command"
    );
    press_delete(&mut app);
    assert_eq!(
        commands(&mut app),
        [turret],
        "the enabled key raises one command"
    );
}

/// The conversion can preview a refund even when Remove is disabled. A
/// removed part that returns nothing has no conversion, regardless of the gate.
#[test]
fn refused_removal_previews_its_refund_and_empty_refunds_hide_the_conversion() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<Font>();
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.insert_resource(InterfaceIcons::blank());
    app.insert_resource(nova_input::prelude::InputBindings::from_actions(
        flight_bindings(),
    ));
    app.insert_resource(test_items());
    app.add_systems(
        Update,
        (update_hull_panel, update_hull_section_views).chain(),
    );
    let (_, hull, _, _) = spawn_scripted_ship(app.world_mut());
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();
    let root = app.world_mut().spawn_empty().id();
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            commands
                .entity(root)
                .with_children(|parent| spawn_ship_panel(parent, &InterfaceIcons::blank()));
        })
        .unwrap();
    let remove = app
        .world_mut()
        .query::<(Entity, &HullPanelButton)>()
        .iter(app.world())
        .find(|(_, button)| **button == HullPanelButton::Delete)
        .map(|(entity, _)| entity)
        .expect("remove button");
    let refuse = |app: &mut App, parts: &[(ItemDesignId, u32)]| {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.active = true;
        runtime.selected = Some(hull);
        runtime.delete_verdict = Some(Err(SectionDeleteRefusal {
            gate: VerbGate::Disabled,
            reason: "Docked port".to_string(),
            parts: parts.iter().cloned().collect(),
            severed: Vec::new(),
        }));
        app.update();
    };
    // An empty refund row leaves the layout, or its gap pushes Remove down.
    let has_refund = |app: &mut App| {
        let filled = !texts_under::<panel::HullSectionRefund>(app).is_empty();
        let drawn = app
            .world_mut()
            .query_filtered::<&Node, With<panel::HullSectionRefund>>()
            .single(app.world())
            .unwrap()
            .display
            != Display::None;
        assert_eq!(drawn, filled, "the refund row shows only with a refund");
        filled
    };
    let disabled_remove = |app: &App| {
        assert_eq!(
            app.world().get::<VerbGate>(remove),
            Some(&VerbGate::Disabled),
            "disabled, and a tag comes only from a Tagged gate"
        );
        assert_eq!(
            app.world().get::<Tooltip>(remove).map(|tip| tip.0.as_str()),
            Some("Docked port")
        );
    };

    refuse(&mut app, &[(ItemDesignId::from("base/HullPlate"), 2)]);
    disabled_remove(&app);
    let card = texts_under::<panel::HullSectionRefund>(&mut app);
    assert!(
        [" × ", "1", "HULL-1", "2", "Hull plate"]
            .iter()
            .all(|want| card.iter().any(|text| text == want)),
        "the card takes the section in and gives the parts out: {card:?}"
    );

    refuse(&mut app, &[]);
    disabled_remove(&app);
    assert!(!has_refund(&mut app));

    let panel = ItemDesignId::from("base/Panel");
    let inputs = [(panel.clone(), 1)];
    let allow = |app: &mut App, health_share: f32| {
        let parts = StripTarget {
            inputs: &inputs,
            strip_yield: 0.5,
            strip_keep: Some(&panel),
            health_share,
        }
        .parts();
        app.world_mut().resource_mut::<HullRuntime>().delete_verdict = Some(Ok(parts));
        app.update();
    };
    allow(&mut app, 1.0);
    assert!(has_refund(&mut app));
    allow(&mut app, 0.99);
    assert_eq!(app.world().get::<VerbGate>(remove), Some(&VerbGate::Ready));
    assert!(!has_refund(&mut app));
}

#[test]
fn update_ship_panel_reflects_selection() {
    // The live refresh system wires the pure helpers into the panel tree and
    // caches the button-enabled flags the observers read. Reverting it to a
    // no-op must fail this (the fact rows would stay empty and the flags stay
    // false). Scheduled rather than run once, so typing reads as a change.
    let items = test_items();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<Font>();
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.insert_resource(InterfaceIcons::blank());
    app.insert_resource(nova_input::prelude::InputBindings::from_actions(
        flight_bindings(),
    ));
    app.insert_resource(test_items());
    app.add_systems(
        Update,
        (update_hull_panel, update_hull_section_views).chain(),
    );
    let (ship, hull, turret, thruster) = spawn_scripted_ship(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &items,
        400_000,
        [(ItemDesignId::from("base/HullPlate"), 1)],
    ));
    app.world_mut()
        .entity_mut(turret)
        .insert(SpaceshipTurretInputBinding(vec![
            KeyCode::KeyK.into(),
            MouseButton::Left.into(),
        ]));
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();

    // Build the panel subtree under a root, the way `spawn_body` does.
    let root = app.world_mut().spawn_empty().id();
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            commands
                .entity(root)
                .with_children(|parent| spawn_ship_panel(parent, &InterfaceIcons::blank()));
        })
        .unwrap();

    {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.active = true;
        runtime.selected = Some(hull);
        runtime.repair_target = Some(hull);
        runtime.requested_plates = Some(1);
    }
    app.update();

    let shown = |app: &mut App, want: HullPanelField| -> bool {
        app.world_mut()
            .query::<(&HullPanelField, &Node)>()
            .iter(app.world())
            .find(|(field, _)| **field == want)
            .map(|(_, node)| node.display != Display::None)
            .expect("panel part")
    };
    assert!(
        texts_under::<HullSectionHead>(&mut app).contains(&"HULL-1".to_string()),
        "the head names the code"
    );
    assert!(
        !shown(&mut app, HullPanelField::Control),
        "a hull has no control row"
    );
    assert!(
        shown(&mut app, HullPanelField::RepairForm),
        "a damaged hull shows the repair form"
    );
    let amount = |app: &mut App| -> Amount {
        *app.world_mut()
            .query_filtered::<&Amount, With<HullRepairQuantity>>()
            .single(app.world())
            .unwrap()
    };
    assert_eq!(
        amount(&mut app),
        Amount {
            value: 1,
            min: 1,
            max: 1
        },
        "the amount row runs to the one free plate"
    );

    // A damaged hull with plates caches repair ENABLED for the observer.
    let runtime = app.world().resource::<HullRuntime>();
    assert!(
        runtime.panel_repair_enabled,
        "a damaged hull with plates is repairable -> repair enabled",
    );

    // The turret's binding takes its row, a key per source; with no
    // keycap art loaded each key reads its text.
    app.world_mut().resource_mut::<HullRuntime>().selected = Some(turret);
    app.update();
    let mut keys = texts_under::<panel::HullControlKeys>(&mut app);
    keys.sort();
    assert_eq!(keys, ["K", "Left Mouse"]);
    assert!(shown(&mut app, HullPanelField::Control));

    // A move of the amount row is the draft; one past the free plates drops
    // to the most the row shows, so Repair asks what the row reads.
    let row = app
        .world_mut()
        .query_filtered::<Entity, With<HullRepairQuantity>>()
        .single(app.world())
        .unwrap();
    let repair = app
        .world_mut()
        .query_filtered::<(Entity, &HullPanelButton), Without<Text>>()
        .iter(app.world())
        .find(|(_, button)| **button == HullPanelButton::Repair)
        .map(|(entity, _)| entity)
        .expect("repair button");
    app.world_mut().resource_mut::<HullRuntime>().selected = Some(hull);
    app.update();
    app.world_mut()
        .resource_mut::<HullRuntime>()
        .requested_plates = Some(2);
    app.update();
    assert_eq!(
        app.world().resource::<HullRuntime>().requested_plates,
        Some(1)
    );
    app.world_mut().trigger(AmountChanged {
        entity: row,
        value: 1,
    });
    app.update();
    assert_eq!(
        app.world().resource::<HullRuntime>().requested_plates,
        Some(1)
    );
    assert!(app.world().resource::<HullRuntime>().panel_repair_enabled);
    assert_eq!(app.world().get::<VerbGate>(repair), Some(&VerbGate::Ready));
    let card = texts_under::<HullRepairCard>(&mut app);
    assert!(
        ["1", "Hull plate", "4 s", "HULL-1"]
            .iter()
            .all(|want| card.iter().any(|text| text == want)),
        "the card asks one plate for 4 s to repair HULL-1: {card:?}"
    );
    let head = texts_under::<HullSectionHead>(&mut app);
    assert!(
        head.iter().any(|text| text == "80% → 100%"),
        "Integrity reads the draft's result: {head:?}"
    );

    // A section selected at full integrity has no draft of its own yet. The
    // damage that makes it repairable starts its draft at Max, as in the
    // Ship lesson where the turret is hurt after the pane selects it.
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &items,
        400_000,
        [(ItemDesignId::from("base/HullPlate"), 10)],
    ));
    app.world_mut().resource_mut::<HullRuntime>().selected = Some(thruster);
    app.update();
    assert!(!shown(&mut app, HullPanelField::RepairForm));
    app.world_mut().get_mut::<Health>(thruster).unwrap().current = 8.0;
    app.update();
    assert_eq!(
        app.world().resource::<HullRuntime>().requested_plates,
        Some(5),
        "92 missing HP at 20 HP a plate"
    );
    assert_eq!(amount(&mut app).value, 5);
    assert!(app.world().resource::<HullRuntime>().panel_repair_enabled);

    // Later damage keeps the player's draft.
    app.world_mut().trigger(AmountChanged {
        entity: row,
        value: 2,
    });
    app.update();
    app.world_mut().get_mut::<Health>(thruster).unwrap().current = 4.0;
    app.update();
    assert_eq!(
        app.world().resource::<HullRuntime>().requested_plates,
        Some(2)
    );
    assert_eq!(amount(&mut app).value, 2);

    // A damaged section selected before the player ship's inventory exists
    // starts at Max once the inventory arrives, then keeps the player's draft.
    app.world_mut().entity_mut(ship).remove::<ShipInventory>();
    app.world_mut().resource_mut::<HullRuntime>().selected = Some(turret);
    app.update();
    assert!(!shown(&mut app, HullPanelField::RepairForm));
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &items,
        400_000,
        [(ItemDesignId::from("base/HullPlate"), 10)],
    ));
    app.update();
    assert_eq!(
        app.world().resource::<HullRuntime>().requested_plates,
        Some(3),
        "48 missing HP at 20 HP a plate"
    );
    assert_eq!(amount(&mut app).value, 3);
    assert!(app.world().resource::<HullRuntime>().panel_repair_enabled);
    app.world_mut().trigger(AmountChanged {
        entity: row,
        value: 1,
    });
    app.update();
    app.world_mut().get_mut::<Health>(turret).unwrap().current = 6.0;
    app.update();
    assert_eq!(
        app.world().resource::<HullRuntime>().requested_plates,
        Some(1)
    );
}

/// The Section panel as the page builds it: the Placing block over the
/// selection's blocks.
fn spawn_ship_panel(parent: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    spawn_hull_held_block(parent, icons);
    parent
        .spawn((HullSelectionBlock, Node::default()))
        .with_children(spawn_hull_section_panel);
}

/// Every text and text span under the nodes carrying `T`, in no order.
fn texts_under<T: Component>(app: &mut App) -> Vec<String> {
    let mut stack: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<T>>()
        .iter(app.world())
        .collect();
    assert!(!stack.is_empty(), "a node carries the marker");
    let mut texts = Vec::new();
    while let Some(entity) = stack.pop() {
        if let Some(text) = app.world().get::<Text>(entity) {
            texts.push(text.0.clone());
        }
        if let Some(span) = app.world().get::<TextSpan>(entity) {
            texts.push(span.0.clone());
        }
        if let Some(children) = app.world().get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    texts
}

/// Build the same panel subtree as [`update_ship_panel_reflects_selection`],
/// but without a `PlayerSpaceshipMarker` entity: `SpaceshipRootMarker`
/// requires `ShipInventory`, so the only way to lack one is to lack the
/// player ship itself, as during a transition between ships.
fn spawn_ship_panel_app_without_inventory() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<Font>();
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.insert_resource(InterfaceIcons::blank());
    app.insert_resource(nova_input::prelude::InputBindings::from_actions(
        flight_bindings(),
    ));
    let (ship, hull, _turret, _thruster) = spawn_scripted_ship(app.world_mut());
    app.world_mut()
        .entity_mut(ship)
        .remove::<PlayerSpaceshipMarker>();
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();

    let root = app.world_mut().spawn_empty().id();
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            commands
                .entity(root)
                .with_children(|parent| spawn_ship_panel(parent, &InterfaceIcons::blank()));
        })
        .unwrap();
    (app, hull)
}

#[test]
fn update_ship_panel_shows_no_section_without_a_player_inventory() {
    // Mid-transition the Hull pane can turn active before the player ship's
    // ShipInventory lands; the panel must fall back to the no-section state
    // instead of panicking a `single().expect(..)` on the missing inventory.
    let (mut app, hull) = spawn_ship_panel_app_without_inventory();
    {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.active = true;
        runtime.selected = Some(hull);
    }

    app.world_mut().run_system_once(update_hull_panel).unwrap();

    let form = app
        .world_mut()
        .query_filtered::<(&HullPanelField, &Node), Without<Text>>()
        .iter(app.world())
        .find(|(field, _)| **field == HullPanelField::RepairForm)
        .map(|(_, node)| node.display)
        .expect("repair form");
    assert_eq!(form, Display::None, "no hold, no repair form");
    assert!(!app.world().resource::<HullRuntime>().panel_repair_enabled);
}

/// A section already at full integrity has no repair form. A damaged one
/// with no free plate keeps its form: the amount reads 0 / 0 and Repair is
/// disabled, while the card still asks for the plate a full repair takes.
#[test]
fn a_damaged_section_reads_zero_of_zero_until_plates_arrive_then_opens_at_max() {
    let items = test_items();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<Font>();
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.insert_resource(InterfaceIcons::blank());
    app.insert_resource(nova_input::prelude::InputBindings::from_actions(
        flight_bindings(),
    ));
    app.insert_resource(test_items());
    let (ship, hull, _turret, thruster) = spawn_scripted_ship(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &items,
        400_000,
        Vec::<(ItemDesignId, u32)>::new(),
    ));
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();

    let root = app.world_mut().spawn_empty().id();
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            commands
                .entity(root)
                .with_children(|parent| spawn_ship_panel(parent, &InterfaceIcons::blank()));
        })
        .unwrap();

    {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.active = true;
        runtime.selected = Some(thruster);
        runtime.repair_target = Some(thruster);
        runtime.requested_plates = Some(1);
    }
    app.world_mut().run_system_once(update_hull_panel).unwrap();
    let form_display = |app: &mut App| {
        app.world_mut()
            .query_filtered::<(&HullPanelField, &Node), Without<Text>>()
            .iter(app.world())
            .find(|(field, _)| **field == HullPanelField::RepairForm)
            .map(|(_, node)| node.display)
            .expect("repair form")
    };
    assert_eq!(form_display(&mut app), Display::None);

    {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.selected = Some(hull);
    }
    app.world_mut().run_system_once(update_hull_panel).unwrap();
    app.world_mut()
        .run_system_once(update_hull_section_views)
        .unwrap();
    app.world_mut().flush();
    assert_eq!(form_display(&mut app), Display::Flex);
    let amount = *app
        .world_mut()
        .query_filtered::<&Amount, With<HullRepairQuantity>>()
        .single(app.world())
        .unwrap();
    assert_eq!(
        amount,
        crate::craft::craft_amount(0, 0),
        "the amount reads 0 / 0"
    );
    assert!(amount.is_short());
    let repair = app
        .world_mut()
        .query::<(&HullPanelButton, &VerbGate)>()
        .iter(app.world())
        .find(|(button, _)| **button == HullPanelButton::Repair)
        .map(|(_, gate)| gate.clone())
        .expect("repair button");
    assert_eq!(repair, VerbGate::Disabled);
    assert!(!app.world().resource::<HullRuntime>().panel_repair_enabled);
    let card = texts_under::<HullRepairCard>(&mut app);
    let plate = items.design(&ItemDesignId::from("base/HullPlate"));
    let item_hover = app
        .world_mut()
        .query::<&TooltipCard>()
        .iter(app.world())
        .any(|card| {
            card.item.name == plate.name && card.item.about == plate.about && card.blocks.is_empty()
        });
    assert!(
        ["0/1", "Hull plate", "4 s", "HULL-1"]
            .iter()
            .all(|want| card.iter().any(|text| text == want))
            && item_hover,
        "the card asks the one plate a full repair takes, 0 in hold: {card:?}"
    );

    // Plates bought while the section stays picked open the row at Max,
    // with Repair ready, as a selection with plates aboard does.
    app.world_mut().get_mut::<ShipInventory>(ship).unwrap().add(
        &items,
        &ItemDesignId::from("base/HullPlate"),
        4,
    );
    app.world_mut().run_system_once(update_hull_panel).unwrap();
    let amount = *app
        .world_mut()
        .query_filtered::<&Amount, With<HullRepairQuantity>>()
        .single(app.world())
        .unwrap();
    assert_eq!(
        amount,
        crate::craft::craft_amount(1, 1),
        "the amount reads 1 / 1"
    );
    assert_eq!(
        app.world().resource::<HullRuntime>().requested_plates,
        Some(1),
        "the draft is the count the row shows"
    );
    assert!(app.world().resource::<HullRuntime>().panel_repair_enabled);
}

#[test]
fn update_ship_panel_hides_the_repair_form_while_a_job_runs_on_the_section() {
    // A repair processed by `apply_hull_recovery_commands` starts a job on the
    // section but leaves `requested_plates` untouched; the panel hides the
    // form, and its field lets go of the keyboard, while the Repairs block
    // shows the job.
    let items = test_items();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<Font>();
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.insert_resource(InterfaceIcons::blank());
    app.insert_resource(nova_input::prelude::InputBindings::from_actions(
        flight_bindings(),
    ));
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();
    app.add_systems(Update, apply_hull_recovery_commands);
    let (ship, hull, _turret, _thruster) = spawn_scripted_ship(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &items,
        400_000,
        [(ItemDesignId::from("base/HullPlate"), 1)],
    ));
    app.world_mut()
        .run_system_once(assign_section_codes)
        .unwrap();

    let root = app.world_mut().spawn_empty().id();
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            commands
                .entity(root)
                .with_children(|parent| spawn_ship_panel(parent, &InterfaceIcons::blank()));
        })
        .unwrap();

    {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.active = true;
        runtime.selected = Some(hull);
        runtime.repair_target = Some(hull);
        runtime.requested_plates = Some(1);
    }
    // Hull starts at 80/100: one plate (20 HP) fills it exactly.
    let press = repair_press(app.world(), hull, 1);
    app.world_mut().write_message(press);
    app.update();
    assert!(app
        .world()
        .get::<ShipRepairJobs>(ship)
        .is_some_and(|jobs| jobs.0.iter().any(|job| job.entity() == Some(hull))));
    assert_eq!(
        app.world().resource::<HullRuntime>().requested_plates,
        Some(1),
        "the processed command's quantity is not silently rewritten"
    );

    let field = app
        .world_mut()
        .query_filtered::<Entity, With<AmountField>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(field)
        .insert(TextFieldFocused::at_end("1"));
    app.world_mut().run_system_once(update_hull_panel).unwrap();

    let form = app
        .world_mut()
        .query_filtered::<(&HullPanelField, &Node), Without<Text>>()
        .iter(app.world())
        .find(|(field, _)| **field == HullPanelField::RepairForm)
        .map(|(_, node)| node.display)
        .expect("repair form");
    assert_eq!(
        form,
        Display::None,
        "a section under repair has no repair form"
    );
    assert!(
        !app.world().entity(field).contains::<TextFieldFocused>(),
        "a hidden form's field lets go of the keyboard"
    );
    assert_eq!(
        app.world().resource::<HullRuntime>().requested_plates,
        Some(1),
        "the panel refresh must not mutate the outstanding request state"
    );
}

/// The ship viewport, standing in the rig's content root.
fn rig_ship_viewport(rig: &mut PanePointerRig) -> Entity {
    let viewport = rig
        .app
        .world_mut()
        .spawn((
            HullViewportMarker,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(0.0),
                left: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .id();
    rig.app
        .world_mut()
        .entity_mut(rig.content_root)
        .add_child(viewport);
    viewport
}

fn rig_section_view(entity: Entity, code: &str) -> HullSectionView {
    HullSectionView {
        repair_rule: ("base/HullPlate".into(), 20.0, 4.0),
        entity,
        code: code.to_string(),
        kind: SectionClass::Hull,
        name: code.to_string(),
        local: Transform::IDENTITY,
        half_extents: Vec3::splat(0.5),
        mass: 1.0,
        link_points: Vec::new(),
        health: None,
        bindings: None,
        main_drive: false,
        inactive: false,
        zero_health: false,
        disabled: false,
    }
}

/// The laid-out border box of a node in window space.
fn rig_rect(rig: &PanePointerRig, entity: Entity) -> Rect {
    let world = rig.app.world();
    let node = world
        .get::<ComputedNode>(entity)
        .unwrap_or_else(|| panic!("{entity:?} never reached UI layout"));
    let xf = world
        .get::<UiGlobalTransform>(entity)
        .unwrap_or_else(|| panic!("{entity:?} has no UI transform"));
    Rect::from_center_size(xf.translation, node.size())
}

/// The Hull pane is the OTHER caller of this hit-target shape, so it is
/// pinned end to end here rather than left to the map's coverage
/// (`pin-each-caller-not-just-shared-core`). Same three checks: the pill
/// touches its dot, and dot / seam / label all select the section through
/// real window picking.
#[test]
fn ship_section_label_and_dot_are_one_unbroken_target() {
    let mut rig = pane_pointer_rig();
    rig.app.init_resource::<HullRuntime>();
    rig.app
        .insert_resource(nova_gameplay::test_support::test_hull_repairs());
    rig.app.init_resource::<HullViewSubject>();
    rig.app.init_resource::<HeldPart>();
    rig.app.init_resource::<HullPlacementPreview>();
    rig.app.add_message::<SectionAddCommand>();
    hear_ui_cues(&mut rig.app);
    let viewport = rig_ship_viewport(&mut rig);

    let section = rig.app.world_mut().spawn_empty().id();
    let view = rig_section_view(section, "HULL-1");
    let at = Vec2::new(384.0, 432.0);
    let dot_entity = rig
        .app
        .world_mut()
        .run_system_once_with(
            |input: In<(Entity, HullSectionView)>, mut commands: Commands| {
                let (viewport, view) = input.0;
                spawn_hull_blip(&mut commands, viewport, &view, &InterfaceIcons::blank())
            },
            (viewport, view),
        )
        .expect("spawning a ship blip through the production path");
    {
        let mut node = rig
            .app
            .world_mut()
            .get_mut::<Node>(dot_entity)
            .expect("the blip has a Node");
        node.left = Val::Px(at.x - HULL_BLIP_PX * 0.5);
        node.top = Val::Px(at.y - HULL_BLIP_PX * 0.5);
        // The projection reveals a badge once it has placed it.
        *rig.app
            .world_mut()
            .get_mut::<Visibility>(dot_entity)
            .expect("the blip has a Visibility") = Visibility::Inherited;
    }
    settle(&mut rig.app);

    // The code pill exists only for the SELECTION, so select the section the
    // way a click would and let the production system reveal it.
    rig.app.world_mut().resource_mut::<HullRuntime>().selected = Some(section);
    rig.app
        .world_mut()
        .run_system_once(label_the_selected_section)
        .expect("labelling the selection");
    settle(&mut rig.app);

    let label = {
        let world = rig.app.world();
        let children = world
            .get::<Children>(dot_entity)
            .expect("the blip has a label child");
        let labels: Vec<Entity> = children
            .iter()
            .filter(|child| world.get::<HullBlipLabel>(*child).is_some())
            .collect();
        assert_eq!(labels.len(), 1, "the dot carries ONE code pill");
        labels[0]
    };
    let dot = rig_rect(&rig, dot_entity);
    let pill = rig_rect(&rig, label);
    assert!(
        pill.min.x <= dot.max.x + 0.01,
        "the label pill starts at x {} but the dot ends at x {} - {:.1} px of \
         dead band between the two halves of one target",
        pill.min.x,
        dot.max.x,
        pill.min.x - dot.max.x,
    );

    // The same seam sweep the map pane gets, at pixel centres (the shared edge
    // itself is a measure-zero boundary `contains_point` excludes).
    let y = dot.center().y;
    let first = dot.center().x + 0.5;
    let last = pill.min.x + 6.0;
    // Counted, not accumulated - see the map pane's twin of this sweep.
    let steps = ((last - first).floor() as i32 + 1).max(0);
    let mut probed = 0;
    for step in 0..steps {
        let x = first + step as f32;
        let window_px = Vec2::new(x, y);
        rig.app.world_mut().resource_mut::<HullRuntime>().selected = None;
        click_at(&mut rig, window_px);
        assert_eq!(
            rig.app.world().resource::<HullRuntime>().selected,
            Some(section),
            "clicking window px {window_px:?} - between the dot's centre and 6 px \
             into the pill - must select the section",
        );
        probed += 1;
    }
    assert!(
        probed >= 12,
        "the sweep only probed {probed} points - it is not crossing the seam"
    );
    // Each probe selected the section afresh, so each clicked once.
    assert_eq!(take_cues(&mut rig.app), vec![UiSfx::MenuSelect; probed]);
    // The selected section again changes nothing and stays silent.
    click_at(&mut rig, Vec2::new(first, y));
    assert!(take_cues(&mut rig.app).is_empty());
}

/// The carrier's inspector used to draw 2081 code pills at once. Every
/// section keeps its clickable dot and its class glyph; only the selection
/// spells out its code.
#[test]
fn only_the_selected_section_spells_out_its_code() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<Font>();
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();

    let viewport = app.world_mut().spawn_empty().id();
    let mut blips = Vec::new();
    for (index, kind) in [
        SectionClass::Hull,
        SectionClass::Thruster,
        SectionClass::Turret,
    ]
    .into_iter()
    .enumerate()
    {
        let mut view = view_fixture(kind, None);
        view.entity = app.world_mut().spawn_empty().id();
        view.code = format!("{}-{index}", code_prefix(kind));
        let spawned = view.clone();
        let blip = app
            .world_mut()
            .run_system_once(move |mut commands: Commands| {
                spawn_hull_blip(&mut commands, viewport, &spawned, &InterfaceIcons::blank())
            })
            .unwrap();
        blips.push((view.entity, blip, kind));
    }

    let labelled = |app: &mut App| -> usize {
        let world = app.world_mut();
        world
            .query_filtered::<&Visibility, With<HullBlipLabel>>()
            .iter(world)
            .filter(|visibility| **visibility != Visibility::Hidden)
            .count()
    };

    // Nothing selected: every pill is down, and every section still has the
    // dot that selects it.
    app.world_mut()
        .run_system_once(label_the_selected_section)
        .unwrap();
    assert_eq!(
        labelled(&mut app),
        0,
        "an unselected schematic shows no codes"
    );
    let dots = app
        .world_mut()
        .query_filtered::<(), With<HullBlip>>()
        .iter(app.world())
        .count();
    assert_eq!(dots, blips.len(), "every section keeps its clickable dot");

    // Selecting one raises exactly its pill.
    let (section, blip, _) = blips[1];
    app.world_mut().resource_mut::<HullRuntime>().selected = Some(section);
    app.world_mut()
        .run_system_once(label_the_selected_section)
        .unwrap();
    assert_eq!(labelled(&mut app), 1, "only the selection is spelled out");
    let children: Vec<Entity> = app
        .world()
        .get::<Children>(blip)
        .expect("the blip has children")
        .iter()
        .collect();
    assert!(
        children.iter().any(|child| {
            app.world().get::<HullBlipLabel>(*child).is_some()
                && app.world().get::<Visibility>(*child) != Some(&Visibility::Hidden)
        }),
        "the raised pill belongs to the selected section"
    );
}

/// The section panel laid out by bevy_ui under both shipped themes, around a
/// damaged hull docked at a refit with one plate free: the repair amount row
/// is one line, every shown verb is one control high, and a hidden block (the
/// hull's Control, Remove away from a refit) takes no space.
#[test]
fn ship_panel_blocks_lay_out_on_the_kit() {
    use bevy::{
        a11y::AccessibilityPlugin,
        camera::{visibility::VisibilityPlugin, ComputedCameraValues, RenderTargetInfo},
        image::TextureAtlasLayout,
        math::UVec2,
        text::TextPlugin,
        ui::UiPlugin,
        window::{PrimaryWindow, WindowEvent, WindowResolution},
    };
    use nova_ui::{
        prelude::{
            metrics::{CONTROL_H, ROW_H},
            AmountMax,
        },
        theme::{
            base::base_ui_themes, GameUiThemes, SelectedUiTheme, HARDWARE_THEME_ID,
            PHOSPHOR_THEME_ID,
        },
        NovaUiPlugin,
    };

    const WINDOW: UVec2 = UVec2::new(1280, 1000);
    for theme in [PHOSPHOR_THEME_ID, HARDWARE_THEME_ID] {
        let items = test_items();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            TransformPlugin,
            AccessibilityPlugin,
            VisibilityPlugin,
            InputPlugin,
            bevy::picking::input::PointerInputPlugin,
            bevy::picking::PickingPlugin,
            bevy::picking::InteractionPlugin,
            TextPlugin,
            UiPlugin,
            NovaUiPlugin,
        ));
        app.add_message::<WindowEvent>();
        app.init_asset::<Image>().init_asset::<TextureAtlasLayout>();
        app.init_asset::<Mesh>()
            .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>();
        app.insert_resource(GameUiThemes(base_ui_themes()));
        app.insert_resource(SelectedUiTheme(theme.to_string()));
        app.world_mut().spawn((
            Window {
                resolution: WindowResolution::new(WINDOW.x, WINDOW.y),
                ..default()
            },
            PrimaryWindow,
        ));
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: WINDOW,
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                ..default()
            },
            IsDefaultUiCamera,
        ));
        app.init_resource::<HullRuntime>();
        app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
        app.init_resource::<HullViewSubject>();
        app.init_resource::<HeldPart>();
        app.insert_resource(InterfaceIcons::blank());
        app.insert_resource(test_items());
        app.insert_resource(nova_input::prelude::InputBindings::from_actions(
            flight_bindings(),
        ));
        app.add_systems(
            Update,
            (update_hull_panel, update_hull_section_views).chain(),
        );
        let (ship, hull, _turret, _thruster) = spawn_scripted_ship(app.world_mut());
        app.world_mut().entity_mut(ship).insert(ShipInventory::new(
            &items,
            400_000,
            [(ItemDesignId::from("base/HullPlate"), 1)],
        ));
        app.world_mut()
            .run_system_once(assign_section_codes)
            .unwrap();
        let root = app
            .world_mut()
            .spawn(Node {
                width: Val::Px(360.0),
                height: Val::Px(WINDOW.y as f32),
                ..default()
            })
            .id();
        app.world_mut()
            .run_system_once(move |mut commands: Commands| {
                commands
                    .entity(root)
                    .with_children(|parent| spawn_ship_panel(parent, &InterfaceIcons::blank()));
            })
            .unwrap();
        {
            let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
            runtime.active = true;
            runtime.selected = Some(hull);
            runtime.delete_verdict = Some(Ok(std::collections::BTreeMap::new()));
        }
        for _ in 0..4 {
            app.update();
        }

        let size = |app: &App, entity: Entity| {
            app.world()
                .get::<ComputedNode>(entity)
                .expect("a laid-out node")
                .size()
        };
        let centre_y = |app: &App, entity: Entity| {
            let node = app.world().get::<ComputedNode>(entity).unwrap();
            app.world()
                .get::<UiGlobalTransform>(entity)
                .unwrap()
                .translation
                .y
                * node.inverse_scale_factor()
        };
        let named = |app: &mut App, name: &str| {
            app.world_mut()
                .query::<(Entity, &Name)>()
                .iter(app.world())
                .find(|(_, n)| n.as_str() == name)
                .map(|(entity, _)| entity)
                .unwrap_or_else(|| panic!("{theme}: a node named {name}"))
        };

        let row = app
            .world_mut()
            .query_filtered::<Entity, With<HullRepairQuantity>>()
            .single(app.world())
            .unwrap();
        let row_centre = centre_y(&app, row);
        assert!(size(&app, row).y > 0.0, "{theme}: the repair row shows");
        for name in [
            "HullRepairField",
            "HullRepairTop",
            "HullRepairSlider",
            "HullRepairMax",
        ] {
            let part = named(&mut app, name);
            let centre = centre_y(&app, part);
            assert!(
                (centre - row_centre).abs() <= 0.5,
                "{theme}: {name} centres at {centre}, the row at {row_centre}"
            );
        }

        let buttons: Vec<(Entity, Option<String>, bool)> = app
            .world_mut()
            .query_filtered::<(Entity, Option<&Name>, Has<AmountMax>), With<Button>>()
            .iter(app.world())
            .map(|(entity, name, max)| (entity, name.map(|name| name.to_string()), max))
            .collect();
        let mut shown = Vec::new();
        for (button, name, max) in buttons {
            let height = size(&app, button).y;
            if height > 0.0 {
                assert!(
                    // An amount row's Max is a row-size verb.
                    (height - if max { ROW_H } else { CONTROL_H }).abs() <= 0.5,
                    "{theme}: verb {name:?} is {height} px high"
                );
                shown.extend(name);
            }
        }
        for name in ["HullRepair", "HullDelete", "HullRepairMax"] {
            assert!(
                shown.iter().any(|shown| shown == name),
                "{theme}: {name} is laid out ({shown:?})"
            );
        }

        let block = |app: &mut App, field: HullPanelField| {
            app.world_mut()
                .query::<(Entity, &HullPanelField)>()
                .iter(app.world())
                .find(|(_, shown)| **shown == field)
                .map(|(entity, _)| entity)
                .expect("a panel block")
        };
        let control = block(&mut app, HullPanelField::Control);
        assert_eq!(
            size(&app, control),
            Vec2::ZERO,
            "{theme}: a hull has no Control"
        );
        let salvage = block(&mut app, HullPanelField::Salvage);
        assert!(size(&app, salvage).y > 0.0, "{theme}: Remove shows docked");

        app.world_mut().resource_mut::<HullRuntime>().delete_verdict =
            Some(Err(SectionDeleteRefusal {
                gate: VerbGate::Hidden,
                reason: String::new(),
                parts: Default::default(),
                severed: Vec::new(),
            }));
        for _ in 0..2 {
            app.update();
        }
        assert_eq!(
            size(&app, salvage),
            Vec2::ZERO,
            "{theme}: away from a refit Remove takes no space"
        );
    }
}

/// Whether `StationSite` let the player ship refit, read the way the
/// Catalogue's part list and the placement ghost read it.
#[derive(Resource, Default)]
struct RefitOffered(bool);

/// A run that hides Refit, docked at a living station that refits: the Hull
/// page stays on Sections with no Catalogue switch, and the station offers
/// no refit. The same dock in a run that shows Refit shows both, so the
/// fixture dock is one that refits.
#[test]
fn a_run_that_hides_refit_shows_no_catalogue_switch_or_refit_while_docked_at_a_refit() {
    use InterfaceFeatureType::{Hull, Inventory, Map};
    for (features, refits) in [
        (InterfaceFeatures::every(), true),
        (InterfaceFeatures::from_list(&[Map, Hull, Inventory]), false),
    ] {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(features);
        app.init_resource::<GameResearchTree>();
        app.init_resource::<PlayerResearch>();
        app.insert_resource(HullRuntime {
            active: true,
            view: HullViewType::Catalogue,
            ..default()
        });
        app.init_resource::<HullViewSubject>();
        app.init_resource::<RefitOffered>();
        app.add_systems(
            Update,
            (
                update_hull_view,
                |site: StationSite, mut offered: ResMut<RefitOffered>| {
                    offered.0 = site.gate(StationSiteType::Refit);
                },
            ),
        );
        let world = app.world_mut();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                ShipDesignSections(Vec::new()),
            ))
            .id();
        dock_at_refit(&mut app, player, 0.0, false);
        let world = app.world_mut();
        let display = if refits { Display::Flex } else { Display::None };
        // The switch starts the other way, so only the view update shows it.
        let switch = world
            .spawn((
                HullViewSwitch,
                Node {
                    display: if refits { Display::None } else { Display::Flex },
                    ..default()
                },
            ))
            .id();
        app.update();

        let runtime = app.world().resource::<HullRuntime>();
        assert_eq!(runtime.refits, refits, "Refit shown: {refits}");
        let view = if refits {
            HullViewType::Catalogue
        } else {
            HullViewType::Sections
        };
        assert_eq!(runtime.view, view, "Refit shown: {refits}");
        assert_eq!(
            app.world().get::<Node>(switch).unwrap().display,
            display,
            "the Catalogue switch, Refit shown: {refits}"
        );
        assert_eq!(
            app.world().resource::<RefitOffered>().0,
            refits,
            "the station's refit, Refit shown: {refits}"
        );
    }
}

/// The undocked player ship with a hull, a port above it and three thrusters
/// round it (`thr_a`, `thr_b`, `thr_c`), under the real spaceship observers and
/// the Hull pane's code, apply, scene, badge and job row systems.
fn thruster_trio_app() -> (App, Entity) {
    use nova_scenario::prelude::{
        spaceship_scenario_object, PlayerControllerConfig, SectionSource, ShipDesign,
        ShipDesignSource, SpaceshipConfig, SpaceshipController, SpaceshipPlugin,
        SpaceshipSectionConfig,
    };

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        InputPlugin,
        SpaceshipPlugin,
    ));
    app.init_asset::<Font>();
    app.init_asset::<Image>();
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.init_resource::<HullRuntime>();
    app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
    app.init_resource::<HullViewSubject>();
    app.init_resource::<HeldPart>();
    app.init_resource::<HullPartPreview>();
    app.init_resource::<HullPlacementPreview>();
    app.init_resource::<ActiveUiTheme>();
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Hull);
    app.insert_resource(InterfaceIcons::blank());
    app.insert_resource(test_items());
    app.insert_resource(GameRecipes::new([
        nova_gameplay::test_support::test_section_recipe("thr_c", &[("base/Panel", 1)]),
    ]));
    app.init_resource::<GameSalvageConsts>();
    nova_gameplay::test_support::show_every_interface_feature(&mut app);
    app.add_message::<SectionRecoveryCommand>();
    app.add_message::<SectionDeleteCommand>();
    app.add_message::<LostSectionRemoveCommand>();
    app.add_systems(
        Update,
        (
            assign_section_codes,
            apply_hull_recovery_commands,
            rebuild_pending_sections,
            apply_hull_lost_remove_commands,
            manage_hull_scene,
            project_hull_blips,
            update_hull_section_job,
        )
            .chain(),
    );
    app.world_mut().spawn((HullViewportMarker, Node::default()));
    app.world_mut()
        .spawn((HullSectionJob::default(), Node::default()));

    let part = |id: &str, kind: SectionKind, position: Vec3| SpaceshipSectionConfig {
        id: id.to_string(),
        position,
        rotation: Quat::IDENTITY,
        source: SectionSource::Inline(SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                name: id.to_string(),
                health: 100.0,
                link_points: [
                    ("px", Vec3::X),
                    ("nx", Vec3::NEG_X),
                    ("py", Vec3::Y),
                    ("ny", Vec3::NEG_Y),
                    ("pz", Vec3::Z),
                    ("nz", Vec3::NEG_Z),
                ]
                .map(|(id, normal)| LinkPoint {
                    id: id.to_string(),
                    position: normal * 0.5,
                    normal,
                })
                .to_vec(),
                ..default()
            },
            kind,
        }),
    };
    let thruster = |id: &str, position: Vec3| {
        let config = ThrusterSectionConfig {
            magnitude: 1000.0,
            ..default()
        };
        part(id, SectionKind::Thruster(config), position)
    };
    let sections = vec![
        part(
            "core",
            SectionKind::Hull(HullSectionConfig::default()),
            Vec3::ZERO,
        ),
        part(
            "port",
            SectionKind::Docking(DockingSectionConfig::default()),
            Vec3::Y,
        ),
        thruster("thr_a", Vec3::NEG_X),
        thruster("thr_b", Vec3::X),
        thruster("thr_c", Vec3::Z),
    ];
    let ship = app
        .world_mut()
        .spawn((
            Transform::default(),
            spaceship_scenario_object(SpaceshipConfig {
                design: ShipDesignSource::Inline(ShipDesign {
                    sections,
                    ..default()
                }),
                controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                ..default()
            }),
        ))
        .id();
    let hold = ShipInventory::new(
        &test_items(),
        1_000_000,
        [
            (ItemDesignId::from("base/HullPlate"), 20),
            ("base/Panel".into(), 1),
        ],
    );
    app.world_mut().entity_mut(ship).insert((
        EntityId::new("player"),
        Health::new(500.0),
        hold,
        ShipCredits(1_000),
        ShipInventoryReports::default(),
    ));
    frames(&mut app);
    (app, ship)
}

fn frames(app: &mut App) {
    for _ in 0..3 {
        app.update();
    }
}

/// The live section of `ship` with design id `id`.
fn live_of(app: &mut App, ship: Entity, id: &str) -> Entity {
    app.world_mut()
        .query_filtered::<(Entity, &EntityId, &ChildOf), With<SectionMarker>>()
        .iter(app.world())
        .find_map(|(entity, found, child)| {
            (found.0 == id && child.parent() == ship).then_some(entity)
        })
        .unwrap_or_else(|| panic!("'{id}' is live"))
}

fn lose(app: &mut App, ship: Entity, ids: &[&str]) {
    for id in ids {
        let section = live_of(app, ship, id);
        app.world_mut().entity_mut(section).despawn();
    }
    frames(app);
}

/// Dock `ship` by its port with a living station that rebuilds `builds`.
fn dock_to_rebuild(app: &mut App, ship: Entity, builds: &str) {
    let port = live_of(app, ship, "port");
    let world = app.world_mut();
    let station = world
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            StationBuilds(vec![builds.to_string()]),
            ShipInventory::new(&test_items(), 1_000_000, []),
            ShipCredits(1_000),
            ShipInventoryReports::default(),
        ))
        .id();
    let station_port = world.spawn(ChildOf(station)).id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: ship,
            first_section: port,
            second_ship: station,
            second_section: station_port,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(ship).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
}

/// Dock `ship` with a living station at `advancement` that refits, the
/// player's own when `owned`, with an empty build list, hold and balance.
fn dock_at_refit(app: &mut App, ship: Entity, advancement: f32, owned: bool) -> Entity {
    let world = app.world_mut();
    let port = world.spawn(ChildOf(ship)).id();
    let station = world
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            StationBuilds(Vec::new()),
            StationResearch::default(),
            StationAdvancement(advancement),
            ShipInventory::new(&test_items(), 1_000_000, []),
            ShipCredits(1_000),
            ShipInventoryReports::default(),
        ))
        .id();
    if owned {
        world.entity_mut(station).insert(OwnedStationMarker);
    }
    let station_port = world.spawn(ChildOf(station)).id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: ship,
            first_section: port,
            second_ship: station,
            second_section: station_port,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(ship).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    station
}

/// The fixture sections of [`fitting_tree`].
const FITTING_SECTIONS: [&str; 4] = ["light_hull", "pdc", "t2part", "granted"];

/// The root, which marks T1 and opens `light_hull`; `t2`, which marks T2;
/// `pdc`, T1, which opens `pdc`; `t2part`, T2, which opens `t2part`; and
/// `grant`, T1, which opens `granted`.
fn fitting_tree() -> GameResearchTree {
    let node = |id: &str, effects| ResearchNodeDesign {
        id: id.into(),
        name: id.to_string(),
        about: format!("{id} for tests."),
        needs: if id == "root" {
            Vec::new()
        } else {
            vec!["root".into()]
        },
        costs: if id == "root" {
            Vec::new()
        } else {
            vec![ResearchCostLine {
                item: "base/ResearchPack".into(),
                count: 1,
                duration_secs: 1.0,
            }]
        },
        effects,
        repeats: false,
        repeat_scale: None,
    };
    let opens = |section: &str| {
        ResearchEffectType::UnlockRecipe(format!("fixture/assemble_{}", section).as_str().into())
    };

    GameResearchTree::new([
        node("root", vec![opens("light_hull")]),
        node("t2", vec![]),
        node("pdc", vec![opens("pdc")]),
        node("t2part", vec![opens("t2part")]),
        node("grant", vec![opens("granted")]),
    ])
}

/// Give `app` the [`fitting_tree`], a player who researched `t2` and
/// `t2part` and was granted `grant`, and a hull block for each fixture
/// section, built from two panels.
fn add_fitting_content(app: &mut App) {
    let tree = fitting_tree();
    let mut research = PlayerResearch::new(&tree, &["grant".into()]);
    research.done.extend(["t2".into(), "t2part".into()]);
    app.insert_resource(research);
    app.insert_resource(tree);
    app.insert_resource(GameRecipes::new(FITTING_SECTIONS.map(|id| {
        nova_gameplay::test_support::test_section_recipe(id, &[("base/Panel", 2)])
    })));
    app.insert_resource(GameSections(
        FITTING_SECTIONS
            .map(|id| SectionConfig {
                base: BaseSectionConfig {
                    id: id.to_string(),
                    name: id.to_string(),
                    health: 100.0,
                    link_points: unit_cube_link_points(),
                    ..default()
                },
                kind: SectionKind::Hull(HullSectionConfig::default()),
            })
            .to_vec(),
    ));
}

/// The station lists every fixture section among its builds, so only the
/// player's blueprints can refuse an add.
#[test]
fn a_direct_place_of_an_unresearched_section_changes_nothing_where_a_granted_one_places() {
    let (mut app, ship) = thruster_trio_app();
    add_fitting_content(&mut app);
    app.add_message::<SectionAddCommand>();
    app.add_systems(Update, apply_hull_add_commands);
    let station = dock_at_refit(&mut app, ship, 0.0, false);
    let items = test_items();
    let panels = |count| ShipInventory::new(&items, 1_000_000, [("base/Panel".into(), count)]);
    app.world_mut().entity_mut(ship).insert(panels(4));
    app.world_mut().entity_mut(station).insert((
        panels(5),
        StationBuilds(FITTING_SECTIONS.map(str::to_string).to_vec()),
    ));
    let books = |app: &App| {
        let world = app.world();
        let design: Vec<(String, String)> = world
            .get::<ShipDesignSections>(ship)
            .expect("the ship has a design")
            .0
            .iter()
            .map(|section| (section.id.clone(), section.config.base.id.clone()))
            .collect();
        let hold = |root| {
            (
                world
                    .get::<ShipInventory>(root)
                    .expect("a root has a hold")
                    .clone(),
                world
                    .get::<ShipCredits>(root)
                    .expect("a root has a balance")
                    .0,
            )
        };
        (design, hold(ship), hold(station))
    };
    let place = |app: &mut App, prototype: &str| {
        app.world_mut().write_message(SectionAddCommand {
            section: "core".to_string(),
            point: "ny".to_string(),
            prototype: prototype.to_string(),
            mount: MountPose::default(),
        });
        frames(app);
    };
    let before = books(&app);

    place(&mut app, "pdc");
    assert_eq!(books(&app), before, "an unresearched section");

    place(&mut app, "granted");
    let (design, own, partner) = books(&app);
    assert_eq!(design.len(), before.0.len() + 1);
    assert!(design.iter().any(|(_, prototype)| prototype == "granted"));
    assert_eq!(own, (panels(2), 1_000), "the ship spends its own panels");
    assert_eq!(
        partner,
        (panels(5), 1_000),
        "nothing is bought from the station"
    );
}

#[test]
fn place_takes_the_players_storage_parts_at_public_and_owned_sites() {
    assert_storage_payment(false);
    assert_storage_payment(true);
}

fn assert_storage_payment(owned: bool) {
    let (mut app, ship) = thruster_trio_app();
    add_fitting_content(&mut app);
    app.add_message::<SectionAddCommand>();
    app.add_systems(Update, apply_hull_add_commands);
    let station = dock_at_refit(&mut app, ship, 0.0, owned);
    let items = test_items();
    let panel = ItemDesignId::from("base/Panel");
    // The hold has no panel, so Storage gives both.
    app.world_mut()
        .entity_mut(ship)
        .insert(ShipInventory::new(&items, 1_000_000, []));
    let mut storage = StationStorage::new(1_000_000);
    storage.add(&items, &panel, 2);
    app.world_mut().entity_mut(station).insert(storage);
    let place = |app: &mut App| {
        app.world_mut().write_message(SectionAddCommand {
            section: "core".to_string(),
            point: "ny".to_string(),
            prototype: "light_hull".to_string(),
            mount: MountPose::default(),
        });
        frames(app);
    };
    let design_len = |app: &App| app.world().get::<ShipDesignSections>(ship).unwrap().0.len();
    let before = design_len(&app);
    let station_balance = app.world().get::<ShipCredits>(station).unwrap().0;
    let station_cargo = app
        .world()
        .get::<ShipInventory>(station)
        .unwrap()
        .count(&panel);
    place(&mut app);
    assert_eq!(design_len(&app), before + 1);
    assert_eq!(
        app.world().get::<ShipCredits>(ship).unwrap().0,
        1_000,
        "Storage parts cost nothing"
    );
    assert_eq!(
        app.world().get::<ShipCredits>(station).unwrap().0,
        station_balance
    );
    assert_eq!(
        app.world()
            .get::<StationStorage>(station)
            .unwrap()
            .count(&panel),
        0
    );
    assert_eq!(
        app.world()
            .get::<ShipInventory>(station)
            .unwrap()
            .count(&panel),
        station_cargo
    );
}

/// The hold has no panel and a board recipe makes them, so Craft of a part
/// that may be fitted queues; nothing queues for one that may not.
#[test]
fn a_catalogue_hides_unresearched_sections() {
    let (mut app, ship) = thruster_trio_app();
    add_fitting_content(&mut app);
    let panel_recipe = RecipeDesign {
        id: "test/section_panel".into(),
        inputs: vec![(ItemDesignId::from("base/HullPlate"), 2)],
        output: RecipeOutput::Item("base/Panel".into(), 1),
        duration_secs: Some(6.0),
    };
    app.world_mut()
        .resource_mut::<GameRecipes>()
        .0
        .insert(panel_recipe.id.clone(), panel_recipe);
    app.init_resource::<CraftRuntime>();
    app.add_message::<CraftStartCommand>();
    app.add_systems(Update, (update_hull_catalogue, apply_craft_start_commands));
    dock_at_refit(&mut app, ship, 0.0, false);
    app.world_mut()
        .run_system_once(|mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(spawn_hull_catalogue);
        })
        .unwrap();
    {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.active = true;
        runtime.view = HullViewType::Catalogue;
        runtime.catalogue.picked = Some("t2part".to_string());
    }
    frames(&mut app);

    let named = |app: &mut App, wanted: &str| -> Vec<(String, Entity)> {
        app.world_mut()
            .query::<(&Name, Entity)>()
            .iter(app.world())
            .filter(|(name, _)| name.as_str().starts_with(wanted))
            .map(|(name, entity)| (name.as_str().to_string(), entity))
            .collect()
    };
    let mut rows = named(&mut app, HULL_PART_PREFIX);
    rows.sort();
    let listed: Vec<&str> = rows
        .iter()
        .map(|(name, _)| &name[HULL_PART_PREFIX.len()..])
        .collect();
    assert_eq!(listed, ["granted", "light_hull", "t2part"]);
    let craft = |app: &mut App, prototype: &str| {
        app.world_mut().write_message(CraftStartCommand {
            ask: CraftAskType::SectionParts {
                prototype: prototype.to_string(),
            },
        });
        frames(app);
        app.world()
            .get::<ShipCraftQueue>(ship)
            .map_or(0, |queue| queue.steps.len())
    };
    assert_eq!(craft(&mut app, "pdc"), 0, "unresearched");
    assert_ne!(
        craft(&mut app, "light_hull"),
        0,
        "the same ask where it fits"
    );
}

/// The code each thruster badge of the view spells, live and lost, sorted.
fn thruster_badges(app: &mut App) -> Vec<String> {
    let badges: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, Or<(With<HullBlip>, With<HullLostBlip>)>>()
        .iter(app.world())
        .collect();
    let world = app.world();
    let mut codes: Vec<String> = badges
        .into_iter()
        .flat_map(|badge| world.get::<Children>(badge).into_iter().flatten())
        .filter(|child| world.get::<HullBlipLabel>(**child).is_some())
        .flat_map(|label| world.get::<Children>(*label).into_iter().flatten())
        .filter_map(|text| world.get::<Text>(*text).map(|text| text.0.clone()))
        .filter(|code| code.starts_with("THR-"))
        .collect();
    codes.sort();
    codes
}

/// A Repair press of `plates` plates on live section `target`, named by its
/// design id as the pane's writers name it.
fn repair_press(world: &World, target: Entity, plates: u32) -> SectionRecoveryCommand {
    SectionRecoveryCommand {
        section: world
            .get::<EntityId>(target)
            .expect("a live section has an id")
            .0
            .clone(),
        ask: RecoveryAskType::Repair { plates },
    }
}

/// Damage the live sections `ids` of `ship` and start a plate repair on each.
fn repair(app: &mut App, ship: Entity, ids: &[&str]) {
    for id in ids {
        let section = live_of(app, ship, id);
        app.world_mut()
            .get_mut::<Health>(section)
            .expect("a section has health")
            .current = 40.0;
        let press = repair_press(app.world(), section, 1);
        app.world_mut().write_message(press);
    }
    frames(app);
}

/// The selected section's Cancel button, by name.
fn cancel_buttons(app: &mut App) -> Vec<(String, Entity)> {
    let mut buttons: Vec<(String, Entity)> = app
        .world_mut()
        .query::<(&Name, Entity)>()
        .iter(app.world())
        .filter(|(name, _)| name.as_str().starts_with("HullRepairCancel-"))
        .map(|(name, entity)| (name.as_str().to_string(), entity))
        .collect();
    buttons.sort();
    buttons
}

/// The section ids the Cancel buttons asked to cancel.
#[derive(Resource, Default)]
struct Cancelled(Vec<String>);

/// Record each cancel request and end its job, as the ship's observer does.
fn record_cancels(app: &mut App) {
    app.init_resource::<Cancelled>();
    app.add_observer(
        |request: On<RepairJobCancelRequest>,
         mut cancelled: ResMut<Cancelled>,
         mut q_jobs: Query<&mut ShipRepairJobs>| {
            cancelled.0.push(request.section.clone());
            q_jobs
                .get_mut(request.entity)
                .expect("the ship has jobs")
                .0
                .retain(|job| job.section != request.section);
        },
    );
}

/// Press the Cancel named `name` and return the section its request named.
fn cancel(app: &mut App, name: &str) -> String {
    let button = cancel_buttons(app)
        .into_iter()
        .find_map(|(found, entity)| (found == name).then_some(entity))
        .unwrap_or_else(|| panic!("no {name}"));
    app.world_mut().trigger(Activate { entity: button });
    app.world_mut().flush();
    frames(app);
    app.world_mut()
        .resource_mut::<Cancelled>()
        .0
        .pop()
        .expect("Cancel asks")
}

/// Thrusters `a < b < c` with `a` and `c` lost and `b` live as `THR-2`:
/// removing `a` leaves one code on each badge. The rebuilt `c` keeps the code
/// its lost block showed, and each Cancel names and cancels its own job.
#[test]
fn a_removed_lost_section_leaves_every_other_section_its_own_code() {
    use nova_world::prelude::WorldConfig;
    use nova_world_base::{prelude::NovaLayeredWorld, test_support::fixture_world_config};

    let (mut app, ship) = thruster_trio_app();
    record_cancels(&mut app);
    assert_eq!(thruster_badges(&mut app), ["THR-1", "THR-2", "THR-3"]);
    lose(&mut app, ship, &["thr_a", "thr_c"]);
    app.world_mut().write_message(LostSectionRemoveCommand {
        section: "thr_a".to_string(),
    });
    frames(&mut app);
    assert_eq!(
        thruster_badges(&mut app),
        ["THR-2", "THR-3"],
        "every badge keeps its own code"
    );

    // Design order would code the lost `c` THR-2. Its head and its line of
    // the rescue bill read THR-3, as its badge does.
    let design = app.world().get::<ShipDesignSections>(ship);
    let by_order = design_section_code(design.expect("a design"), "thr_c");
    assert_eq!(by_order.as_deref(), Some("THR-2"));
    let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
    runtime.selected = None;
    runtime.selected_lost = Some("thr_c".to_string());
    app.world_mut().spawn(HullSectionHead::default());
    app.world_mut()
        .run_system_once(update_hull_section_views)
        .unwrap();
    let head_texts = texts_under::<HullSectionHead>(&mut app);
    assert!(head_texts.contains(&"THR-3".to_string()), "{head_texts:?}");
    app.world_mut().resource_mut::<HullRuntime>().selected_lost = None;
    // With `b` out of action the ship has no drive, so a rescue rebuilds `c`.
    let b = live_of(&mut app, ship, "thr_b");
    app.world_mut().entity_mut(b).insert(SectionInactiveMarker);
    app.insert_resource(fixture_world_config());
    let bill = app
        .world_mut()
        .spawn((HullRescueBill, Tooltip::default()))
        .id();
    update_hull_rescue(app.world_mut());
    let bill = &app.world().get::<Tooltip>(bill).expect("a bill").0;
    assert!(bill.contains("Rebuild THR-3 "), "{bill}");
    app.world_mut()
        .entity_mut(b)
        .remove::<SectionInactiveMarker>();
    app.world_mut()
        .remove_resource::<WorldConfig<NovaLayeredWorld>>();

    repair(&mut app, ship, &["thr_b"]);
    app.world_mut().resource_mut::<HullRuntime>().selected = Some(b);
    frames(&mut app);
    assert_eq!(cancel(&mut app, "HullRepairCancel-THR-2"), "thr_b");
    assert!(cancel_buttons(&mut app).is_empty());

    dock_to_rebuild(&mut app, ship, "thr_c");
    app.world_mut().write_message(SectionRecoveryCommand {
        section: "thr_c".to_string(),
        ask: RecoveryAskType::Rebuild,
    });
    frames(&mut app);
    let c = live_of(&mut app, ship, "thr_c");
    assert_eq!(thruster_badges(&mut app), ["THR-2", "THR-3"]);
    assert_eq!(
        app.world().get::<SectionCode>(c),
        Some(&SectionCode("THR-3".to_string())),
        "the rebuilt section keeps its code"
    );

    repair(&mut app, ship, &["thr_b", "thr_c"]);
    for (section, name, target) in [
        (c, "HullRepairCancel-THR-3", "thr_c"),
        (b, "HullRepairCancel-THR-2", "thr_b"),
    ] {
        app.world_mut().resource_mut::<HullRuntime>().selected = Some(section);
        frames(&mut app);
        assert_eq!(cancel_buttons(&mut app).len(), 1);
        assert_eq!(cancel(&mut app, name), target);
    }
    assert!(cancel_buttons(&mut app).is_empty());
}

/// Rebuild runs only at a station the hull is docked with: a controlled,
/// owned, living station that builds its own lost section rebuilds it only
/// after it docks with one.
#[test]
fn an_owned_station_rebuilds_its_lost_section_only_through_a_dock() {
    let (mut app, ship) = thruster_trio_app();
    app.world_mut().entity_mut(ship).insert((
        StationMarker,
        OwnedStationMarker,
        StationBuilds(vec!["thr_c".to_string()]),
        StationResearch::default(),
        StationAdvancement(0.5),
    ));
    lose(&mut app, ship, &["thr_c"]);
    let rebuild = |app: &mut App| {
        app.world_mut().write_message(SectionRecoveryCommand {
            section: "thr_c".to_string(),
            ask: RecoveryAskType::Rebuild,
        });
        frames(app);
    };
    let live = |app: &mut App| {
        app.world_mut()
            .query_filtered::<(&EntityId, &ChildOf), With<SectionMarker>>()
            .iter(app.world())
            .any(|(found, child)| found.0 == "thr_c" && child.parent() == ship)
    };

    rebuild(&mut app);
    assert!(
        !live(&mut app),
        "an undocked station rebuilds nothing on itself"
    );

    dock_to_rebuild(&mut app, ship, "thr_c");
    rebuild(&mut app);
    assert!(
        live(&mut app),
        "docked, the station rebuilds its lost section"
    );
}

/// The entity named `name`.
fn named_node(app: &mut App, name: &str) -> Entity {
    app.world_mut()
        .query::<(Entity, &Name)>()
        .iter(app.world())
        .find_map(|(entity, each)| (each.as_str() == name).then_some(entity))
        .unwrap_or_else(|| panic!("the pane draws {name}"))
}

/// The verb `word` as the node named `name` draws it: its gate and its
/// hover.
fn drawn_verb(app: &mut App, word: &'static str, name: &str) -> Option<VerbView> {
    let node = named_node(app, name);
    let world = app.world();
    let gate = world
        .get::<VerbGate>(node)
        .cloned()
        .unwrap_or(VerbGate::Ready);
    let hint = world
        .get::<Tooltip>(node)
        .map(|hint| hint.0.clone())
        .unwrap_or_default();
    VerbView::gated(word, name.to_string(), &gate, hint)
}

/// [`thruster_trio_app`] with the side column's Hull and Section panels,
/// drawn by the pane's own systems, and `thr_a` damaged to half and
/// picked. Only `thr_a`'s badge is on the view: the headless camera places
/// none, so the test shows it as the projection would.
fn picked_thruster_app() -> (App, Entity) {
    let (mut app, ship) = thruster_trio_app();
    app.register_input_actions(flight_bindings());
    app.add_systems(
        Update,
        (
            update_hull_summary,
            update_hull_panel,
            update_hull_section_views,
        )
            .chain()
            .after(update_hull_section_job),
    );
    app.world_mut()
        .run_system_once(|mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|column| {
                spawn_hull_summary(column);
                spawn_ship_panel(column, &InterfaceIcons::blank());
            });
        })
        .unwrap();
    let thruster = live_of(&mut app, ship, "thr_a");
    app.world_mut().get_mut::<Health>(thruster).unwrap().current = 50.0;
    app.world_mut().resource_mut::<HullRuntime>().active = true;
    pick_on_view(&mut app, ship, "thr_a");
    (app, ship)
}

/// Pick `section` of `ship`, draw, and show its badge as the projection
/// would place it on the view.
fn pick_on_view(app: &mut App, ship: Entity, section: &str) {
    let live = live_of(app, ship, section);
    app.world_mut().resource_mut::<HullRuntime>().selected = Some(live);
    frames(app);
    let badge = app.world().resource::<HullRuntime>().blips[&live];
    *app.world_mut().get_mut::<Visibility>(badge).unwrap() = Visibility::Inherited;
}

/// The Hull block names no entity of the hull or its sections.
fn assert_no_entity(app: &App, ship: Entity, view: &HullPaneView) {
    let text = format!("{view:?}");
    let world = app.world();
    let sections: Vec<Entity> = world
        .get::<Children>(ship)
        .into_iter()
        .flatten()
        .copied()
        .collect();
    for entity in sections.into_iter().chain([ship]) {
        assert!(!text.contains(&format!("{entity:?}")), "no entity: {text}");
        assert!(
            !text.contains(&entity.to_bits().to_string()),
            "no entity: {text}"
        );
    }
}

/// The player view's Hull block is what the pane drew: the picked damaged
/// thruster's head, its Keybind keys, its Repair amount line and verb with
/// their drawn gates and names, the summary, and the one badge on screen.
#[test]
fn the_hull_export_reads_the_drawn_section_panel_and_the_badges_on_screen() {
    let (mut app, ship) = picked_thruster_app();

    let pane = crate::observe::observe_pane(app.world_mut()).expect("the Hull pane is shown");
    let hull = pane.hull.expect("the Hull block");
    assert_eq!(hull.view, "sections");
    assert!(hull.switch.is_empty(), "undocked, the switch hides");
    assert!(!hull.read_only);
    let page = hull.sections.clone().expect("the Sections view shows");

    let summary = page.summary.expect("the summary is built");
    let drawn = texts_under::<HullSummary>(&mut app);
    assert!(drawn.contains(&summary.integrity), "{drawn:?}");
    assert!(summary.renamable || summary.kind == "Ship");

    assert_eq!(
        page.badges,
        [SectionBadgeView {
            button: "HullSection-THR-1".to_string(),
            code: "THR-1".to_string(),
            family: "Thruster",
            status: "degraded",
            picked: true,
        }],
        "only the badge on the view"
    );
    named_node(&mut app, "HullSection-THR-1");

    let section = page.section.expect("a section is picked");
    assert_eq!((section.code.as_str(), section.lost), ("THR-1", false));
    let head = texts_under::<HullSectionHead>(&mut app);
    for fact in &section.facts {
        assert!(head.contains(&fact.value), "{fact:?} drawn in {head:?}");
    }
    assert_eq!(section.facts[0].label, "Integrity");

    let keybind = section.keybind.expect("a thruster takes a binding");
    let mut keys = keybind.keys.clone();
    keys.sort();
    let mut drawn = texts_under::<HullControlKeys>(&mut app);
    drawn.sort();
    assert_eq!(keys, drawn, "the keys the Keybind row draws");
    assert_eq!(keybind.rebind, drawn_verb(&mut app, "Rebind", "HullRebind"));
    assert!(!keybind.armed);

    let repair = section.repair.expect("half integrity is repairable");
    let row = app
        .world_mut()
        .query_filtered::<&Amount, With<HullRepairQuantity>>()
        .single(app.world())
        .copied()
        .unwrap();
    assert_eq!((repair.quantity, repair.limit), (row.value, row.max));
    assert_eq!(
        (repair.quantity, repair.limit),
        (3, 3),
        "50 HP at 20 HP a plate"
    );
    assert_eq!(
        (repair.field.as_str(), repair.max.as_str()),
        ("HullRepairField", "HullRepairMax")
    );
    named_node(&mut app, &repair.field);
    let verb = drawn_verb(&mut app, "Repair", "HullRepair").expect("Repair shows");
    assert_eq!(repair.verb, verb);
    assert_eq!(verb.state, VerbStateType::Ready);

    assert_eq!(section.job, None, "no job runs");
    assert_eq!(section.rebuild, None, "a live section has no Rebuild");
    assert_eq!(section.remove, None, "undocked, Remove hides");
    assert!(page.queue.is_empty());
    assert_no_entity(&app, ship, &hull);
}

/// A hull shown read-only (an Info of the Ships pane) exports what the pane
/// draws for it: the picked section's head and condition, with no Keybind,
/// Repair, Remove or job, no switch, and no entity.
#[test]
fn the_hull_export_of_a_hull_shown_read_only_lists_no_edit() {
    let (mut app, ship) = picked_thruster_app();
    app.insert_resource(HullViewSubject(HullSubjectType::Info(ship)));
    frames(&mut app);
    pick_on_view(&mut app, ship, "thr_a");

    let pane = crate::observe::observe_pane(app.world_mut()).expect("the Hull pane is shown");
    let hull = pane.hull.expect("the Hull block");
    assert!(hull.read_only);
    assert!(hull.switch.is_empty());
    let page = hull.sections.clone().expect("the Sections view shows");
    assert!(
        !page.summary.as_ref().expect("the summary").renamable,
        "a hull shown read-only renames nothing"
    );
    let section = page.section.expect("the pick stands");
    assert_eq!(section.code, "THR-1");
    assert_eq!(
        (
            &section.keybind,
            &section.repair,
            &section.remove,
            &section.job
        ),
        (&None, &None, &None, &None),
        "no edit on a hull shown read-only"
    );
    assert_eq!(page.badges.len(), 1, "the hidden badges stay out");
    assert_no_entity(&app, ship, &hull);
}

/// Docked at a refit, the Catalogue block lists the parts table as drawn:
/// the player's blueprints only, never an unresearched part, and the
/// picked part with Place as drawn.
#[test]
fn the_hull_catalogue_export_lists_the_drawn_blueprints_and_place_gate() {
    let (mut app, ship) = thruster_trio_app();
    add_fitting_content(&mut app);
    let panel_recipe = RecipeDesign {
        id: "test/section_panel".into(),
        inputs: vec![(ItemDesignId::from("base/HullPlate"), 2)],
        output: RecipeOutput::Item("base/Panel".into(), 1),
        duration_secs: Some(6.0),
    };
    app.world_mut()
        .resource_mut::<GameRecipes>()
        .0
        .insert(panel_recipe.id.clone(), panel_recipe);
    app.add_systems(Update, (update_hull_view, update_hull_catalogue).chain());
    dock_at_refit(&mut app, ship, 0.0, false);
    app.world_mut()
        .run_system_once(|mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(spawn_hull_catalogue);
        })
        .unwrap();
    {
        let mut runtime = app.world_mut().resource_mut::<HullRuntime>();
        runtime.active = true;
        runtime.view = HullViewType::Catalogue;
        runtime.catalogue.picked = Some("t2part".to_string());
    }
    frames(&mut app);

    let pane = crate::observe::observe_pane(app.world_mut()).expect("the Hull pane is shown");
    let hull = pane.hull.expect("the Hull block");
    assert_eq!(hull.view, "catalogue");
    assert!(hull.sections.is_none());
    let switch: Vec<(&str, bool)> = hull
        .switch
        .iter()
        .map(|option| (option.button.as_str(), option.selected))
        .collect();
    assert_eq!(
        switch,
        [("HullView-Sections", false), ("HullView-Catalogue", true)]
    );
    let page = hull.catalogue.clone().expect("the Catalogue view shows");
    assert_eq!(page.filter.len(), GalleryCategory::ROW.len());
    assert!(page.filter[0].selected && page.filter[0].label == "All");

    let mut rows: Vec<&str> = page.rows.iter().map(|row| row.row.as_str()).collect();
    rows.sort_unstable();
    assert_eq!(
        rows,
        ["HullPart-granted", "HullPart-light_hull", "HullPart-t2part"],
        "the blueprints the table draws; the unresearched pdc stays out"
    );
    for row in &page.rows {
        named_node(&mut app, &row.row);
    }
    let picked = page
        .rows
        .iter()
        .find(|row| row.row == "HullPart-t2part")
        .expect("the t2part row");
    assert!(picked.picked);

    let detail = page.detail.expect("t2part is picked");
    assert_eq!(detail.part, "t2part");
    assert_eq!(
        Some(detail.place.clone()),
        drawn_verb(&mut app, "Place", "HullPlace")
    );
    assert_no_entity(&app, ship, &hull);
}

/// In a generated world with no New Game session, as a lesson's, the HUD
/// `CALL SOS` chip tracks stranding on the same frame
/// without building rescue bills, matches `rescue_quote` across driveless,
/// docked, berthing and active-call states, and clears immediately on player
/// loss and world exit before going idle.
#[test]
fn sos_objective_tracks_stranding_and_clears_on_player_loss_and_world_exit() {
    use nova_events::prelude::{GeneratedBodyId, Meters3, SectorCoord};
    use nova_hud::prelude::CallSosObjective;
    use nova_scenario::prelude::{StationBerth, StationBerthType};
    use nova_world::prelude::WorldConfig;
    use nova_world_base::{prelude::NovaLayeredWorld, test_support::fixture_world_config};

    #[derive(Resource, Default)]
    struct SosRuns(u32);

    let (mut app, ship) = thruster_trio_app();
    // `thruster_trio_app` has hull, docking port and thrusters; mark `core` as
    // a flight controller so the ship starts healthy.
    let core = live_of(&mut app, ship, "core");
    app.world_mut()
        .entity_mut(core)
        .insert(ControllerSectionMarker);
    app.init_resource::<CallSosObjective>();
    app.init_resource::<SosRuns>();
    app.add_systems(
        Update,
        (
            rescue::show_call_sos_objective,
            |mut runs: ResMut<SosRuns>| runs.0 += 1,
        )
            .chain()
            .run_if(rescue::sos_objective_active),
    );

    // Outside a generated world with the chip hidden, the system is idle.
    let before_runs = app.world().resource::<SosRuns>().0;
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<SosRuns>().0,
        before_runs,
        "idle outside a generated world when CALL SOS is hidden"
    );
    assert!(!app.world().resource::<CallSosObjective>().shown());

    let config = fixture_world_config();
    app.insert_resource(config.clone());
    // Healthy ship (has thrusters, controller, free docking port): hidden.
    app.update();
    assert!(!app.world().resource::<CallSosObjective>().shown());
    assert!(rescue_quote(app.world(), ship).is_none());

    // Disable all three thrusters -> stranded on the same frame.
    let thrusters: Vec<Entity> = ["thr_a", "thr_b", "thr_c"]
        .into_iter()
        .map(|id| live_of(&mut app, ship, id))
        .collect();
    for thr in &thrusters {
        app.world_mut()
            .entity_mut(*thr)
            .insert(SectionInactiveMarker);
    }
    app.update();
    assert!(
        app.world().resource::<CallSosObjective>().shown(),
        "CALL SOS shows on the same frame the ship becomes stranded"
    );
    assert!(rescue_quote(app.world(), ship).is_some());

    // Active rescue call hides the chip on the same frame.
    app.world_mut().entity_mut(ship).insert(ShipRescueCall::new(
        GeneratedBodyId::new(SectorCoord::ORIGIN, "start_station", 0),
        CivilizationId {
            world_seed: 7,
            node: [0, 0, 0],
        },
        Meters3::ZERO,
        Vec::new(),
    ));
    app.update();
    assert!(!app.world().resource::<CallSosObjective>().shown());
    app.world_mut().entity_mut(ship).remove::<ShipRescueCall>();
    app.update();
    assert!(app.world().resource::<CallSosObjective>().shown());

    // Station berth hides the chip on the same frame.
    app.world_mut().entity_mut(ship).insert(StationBerth {
        station: GeneratedBodyId::new(SectorCoord::ORIGIN, "start_station", 0),
        purpose: StationBerthType::Start,
    });
    app.update();
    assert!(!app.world().resource::<CallSosObjective>().shown());
    app.world_mut().entity_mut(ship).remove::<StationBerth>();
    app.update();
    assert!(app.world().resource::<CallSosObjective>().shown());

    // Driveless design (e.g. owned station) with no working thrusters is not stranded.
    let saved_design = app
        .world()
        .get::<ShipDesignSections>(ship)
        .expect("design")
        .clone();
    let mut driveless = saved_design.clone();
    driveless
        .0
        .retain(|section| section.config.kind.class() != SectionClass::Thruster);
    app.world_mut().entity_mut(ship).insert(driveless);
    app.update();
    assert!(
        !app.world().resource::<CallSosObjective>().shown(),
        "driveless design matches rescue_quote"
    );
    assert!(rescue_quote(app.world(), ship).is_none());
    app.world_mut().entity_mut(ship).insert(saved_design);
    app.update();
    assert!(app.world().resource::<CallSosObjective>().shown());

    // World exit clears the shown chip in one pass, then goes idle.
    app.world_mut()
        .remove_resource::<WorldConfig<NovaLayeredWorld>>();
    app.update();
    assert!(
        !app.world().resource::<CallSosObjective>().shown(),
        "world exit clears CALL SOS"
    );
    let runs_after_exit = app.world().resource::<SosRuns>().0;
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<SosRuns>().0,
        runs_after_exit,
        "after clearing on world exit, no further runs occur outside a generated world"
    );

    // Re-enter the world while stranded, then lose the player ship -> clears same frame.
    app.insert_resource(config);
    app.update();
    assert!(app.world().resource::<CallSosObjective>().shown());
    app.world_mut().entity_mut(ship).despawn();
    app.update();
    assert!(
        !app.world().resource::<CallSosObjective>().shown(),
        "player loss clears CALL SOS"
    );
}

/// `hull_rescue_active` skips `update_hull_rescue` while the Hull pane is
/// closed or on Catalogue, unless a `NO STATION` refusal is held and must
/// clear once the offer ends.
#[test]
fn hull_rescue_active_gates_closed_pane_except_pending_refusal() {
    let mut world = World::new();
    world.init_resource::<HullRuntime>();
    let active = |world: &mut World| world.run_system_once(rescue::hull_rescue_active).unwrap();

    assert!(!active(&mut world), "closed pane with no refusal is idle");

    world.resource_mut::<HullRuntime>().active = true;
    assert!(active(&mut world), "open Sections view updates Distress");

    world.resource_mut::<HullRuntime>().view = HullViewType::Catalogue;
    assert!(
        !active(&mut world),
        "Catalogue view with no refusal skips Distress"
    );

    world.resource_mut::<HullRuntime>().active = false;
    world.resource_mut::<HullRuntime>().view = HullViewType::Sections;
    world.resource_mut::<HullRuntime>().rescue_refused = Some(rescue::RESCUE_NO_STATION);
    assert!(
        active(&mut world),
        "a held NO STATION refusal stays active until cleared"
    );
}
