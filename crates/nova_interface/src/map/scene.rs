//! The map's 3D view: its own camera into a render target, the orbit controls,
//! and the blip overlay projected back onto the viewport.
//!
//! Blips are UI nodes positioned from the camera projection rather than
//! world-space sprites, so they stay a fixed pixel size and stay clickable.
//!
//! Touch this module when changing how the map renders or how it is navigated.

use bevy::{
    camera::{visibility::RenderLayers, ImageRenderTarget, RenderTarget},
    ecs::system::SystemParam,
    picking::hover::Hovered,
    prelude::*,
    // The activatable Button (fires `Activate` on click or keyboard
    // activation), matching the terminal's own buttons.
    ui_widgets::{Activate, Button},
};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_input::prelude::{InputBindings, InputDeviceType};
use nova_ship::prelude::*;
use nova_ui::{
    prelude::{metrics, text, text_toned, KeyChipLabel, TextRole, VerbGate},
    theme::{ActiveUiTheme, UiColorType, BORDER_W},
    widget::{ButtonCueType, ThemedBorder, ThemedFill, ThemedImageTint, ThemedRadius, ThemedText},
};
use nova_world::prelude::FrozenSectors;
use nova_world_base::prelude::waypoint_mark;

use super::{app::*, contacts::*, *};
use crate::{
    icons::{icon_node, BodyIconType, InterfaceIcons},
    pane::{
        interface_shown, legend_entry, view_label_pad, ActionOutcomeType, InterfacePaneType,
        LEGEND_ICON_PX,
    },
    terminal::{NovaOsAppInput, NovaOsCloseTransition},
    // The viewer the Map and Hull panes are two framings of.
    viewer::{cycle_index, orbit_eye, unlit, zoom_radius, OrbitGesture},
};

/// Spawn the schematic scene + camera on map open, tear it down on close.
pub(crate) fn manage_map_scene(
    mut commands: Commands,
    pause: Res<State<PauseStates>>,
    close: Res<NovaOsCloseTransition>,
    pane: Res<InterfacePaneType>,
    mut runtime: ResMut<MapRuntime>,
    images: Option<ResMut<Assets<Image>>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    contacts: MapContacts,
    theme: Res<ActiveUiTheme>,
    q_player: Query<&GlobalTransform, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    // Shown, not active: the scene, camera and selection survive the command
    // modal over the pane. Input gates on the pane owning the screen instead.
    let active = interface_shown(&pause, &close) && *pane == InterfacePaneType::Map;
    if active == runtime.active {
        return;
    }
    runtime.active = active;

    if !active {
        // Tear the scene + blips down.
        if let Some(root) = runtime.scene_root.take() {
            commands.entity(root).despawn();
        }
        for (_, blip) in runtime.blips.drain() {
            commands.entity(blip).try_despawn();
        }
        runtime.camera = None;
        runtime.image = None;
        runtime.picture = None;
        runtime.selected = None;
        runtime.focused_on = None;
        runtime.carried_by = None;
        runtime.goto_requested = false;
        runtime.cancel_requested = false;
        // The chart root went with the scene; its labels sit on the viewport.
        drop_map_chart(&mut commands, &mut runtime);
        runtime.chart = false;
        runtime.view_requested = None;
        runtime.chart_selected = None;
        runtime.chart_show = None;
        runtime.chart_job = None;
        // A reopened panel spawns its foot hidden and its body empty.
        runtime.built = None;
        runtime.foot = MapFoot::default();
        return;
    }

    // Building the scene needs render assets; headless rigs skip it (the pane
    // lifecycle still works). `active` is already recorded above.
    let (Some(mut images), Some(mut meshes), Some(mut materials)) = (images, meshes, materials)
    else {
        return;
    };

    // The map opens framed on the player ship; the pan actions move the focus
    // from here, and `map_focus_follow` carries it along with the ship.
    let focus = q_player
        .iter()
        .next()
        .map(|gt| gt.translation())
        .unwrap_or(Vec3::ZERO);

    let image = images.add(new_render_target_image(UVec2::splat(64)));
    runtime.image = Some(image.clone());

    // Framed on what is actually out there: a scenario spread over 20 km opens
    // showing all of it, a two-ship skirmish opens where it always did.
    let framing = map_radius_default(map_spread(&contacts, focus));
    // Rings a fixed share of the framing thick, so they read at any spread.
    let half_width = framing * 0.0025;
    let ring_mesh: Vec<Handle<Mesh>> = map_ring_radii(framing)
        .iter()
        .map(|r| meshes.add(Torus::new(r - half_width, r + half_width)))
        .collect();
    // Under the blips: the rings are a scale reference, not a contact.
    let (clear, ring_tint, hub_tint) = map_scene_colors(&theme);
    let ring_mat = materials.add(unlit(ring_tint));
    // A UNIT sphere: `map_focus_follow` scales it to whatever is focused, and
    // a sphere is the one shape uniform scaling cannot distort.
    let hub_mesh = meshes.add(Sphere::new(1.0));
    let hub_mat = materials.add(unlit(hub_tint));

    let scene_root = commands
        .spawn((
            MapSceneRoot,
            Name::new("NovaOsMapScene"),
            Transform::default(),
            Visibility::Visible,
        ))
        .id();

    let camera = commands
        .spawn((
            MapCameraMarker,
            Name::new("NovaOsMapCamera"),
            Camera3d::default(),
            Camera {
                order: MAP_CAMERA_ORDER,
                clear_color: ClearColorConfig::Custom(clear),
                is_active: true,
                ..default()
            },
            // RenderTarget is a standalone component in this Bevy version, not a
            // `Camera` field.
            RenderTarget::Image(ImageRenderTarget {
                handle: image,
                scale_factor: 1.0,
            }),
            Transform::from_translation(
                focus + orbit_eye(framing, MAP_THETA_DEFAULT, MAP_PHI_DEFAULT),
            )
            .with_rotation(map_camera_rotation(MAP_THETA_DEFAULT, MAP_PHI_DEFAULT)),
            RenderLayers::layer(MAP_LAYER),
            MapOrbit {
                theta: MAP_THETA_DEFAULT,
                phi: MAP_PHI_DEFAULT,
                radius: framing,
                // Seed the focus on the player ship; the pan actions move it.
                center: focus,
            },
            ChildOf(scene_root),
        ))
        .id();
    runtime.camera = Some(camera);

    // The pick camera, under the root so it goes with the scene. It stands
    // inactive until a pick has a body to film.
    let picture = images.add(new_render_target_image(MAP_PICTURE_PX));
    runtime.picture = Some(picture.clone());
    commands.spawn((map_picture_camera(picture), ChildOf(scene_root)));

    // The distance rings + central hub live under a focus anchor that tracks the
    // orbit center (the selected object, or the player), so the scale reference
    // always surrounds whatever you are looking at (map_focus_follow moves it).
    let anchor = commands
        .spawn((
            MapFocusAnchor,
            Name::new("NovaOsMapFocus"),
            Transform::from_translation(focus),
            Visibility::Visible,
            ChildOf(scene_root),
        ))
        .id();
    for mesh in ring_mesh {
        commands.spawn((
            MapFocusRing,
            Mesh3d(mesh),
            MeshMaterial3d(ring_mat.clone()),
            Transform::default(),
            RenderLayers::layer(MAP_LAYER),
            ChildOf(anchor),
        ));
    }
    commands.spawn((
        MapFocusHub,
        Mesh3d(hub_mesh),
        MeshMaterial3d(hub_mat),
        Transform::from_scale(Vec3::splat(MAP_HUB_MIN.to_engine())),
        RenderLayers::layer(MAP_LAYER),
        ChildOf(anchor),
    ));

    runtime.scene_root = Some(scene_root);
}

/// The scene's clear colour, ring tint and hub tint in `theme`.
fn map_scene_colors(theme: &ActiveUiTheme) -> (Color, Color, Color) {
    (
        theme.color(UiColorType::Surface),
        theme.color_alpha(UiColorType::TextSecondary, 0.45),
        theme.color(UiColorType::Text),
    )
}

/// Repaint the open scene's clear colour, rings and hub when the theme
/// changes. [`manage_map_scene`] reads the theme only when it builds the
/// scene, so a switch with the Map open kept the old theme's ground.
pub(crate) fn restyle_map_scene(
    theme: Res<ActiveUiTheme>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut q_camera: Query<&mut Camera, With<MapCameraMarker>>,
    q_rings: Query<&MeshMaterial3d<StandardMaterial>, With<MapFocusRing>>,
    q_hub: Query<&MeshMaterial3d<StandardMaterial>, With<MapFocusHub>>,
) {
    if !theme.is_changed() {
        return;
    }
    let (clear, ring, hub) = map_scene_colors(&theme);
    for mut camera in &mut q_camera {
        camera.clear_color = ClearColorConfig::Custom(clear);
    }
    let Some(mut materials) = materials else {
        return;
    };
    let tints = q_rings
        .iter()
        .map(|handle| (handle, ring))
        .chain(q_hub.iter().map(|handle| (handle, hub)));
    for (handle, tint) in tints {
        if let Some(mut material) = materials.get_mut(&handle.0) {
            material.base_color = tint;
        }
    }
}

/// Keep the offscreen image sized 1:1 to the viewport node and the camera pass
/// active; patch the viewport `ImageNode` with the RTT handle.
pub(crate) fn reconcile_map_target(
    runtime: Res<MapRuntime>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut q_viewport: Query<(&ComputedNode, &mut ImageNode), With<MapViewportMarker>>,
    mut q_camera: Query<(&mut Camera, &mut Projection), With<MapCameraMarker>>,
) {
    let (Some(image), Some(images)) = (runtime.image.as_ref(), images.as_mut()) else {
        return;
    };
    let Ok((computed, mut node)) = q_viewport.single_mut() else {
        return;
    };
    // A viewport that is not laid out yet measures zero. Attaching the image
    // then lets its placeholder size shape the node, which paints one frame
    // as a square before the real layout lands.
    let desired = computed.size().round().as_uvec2();
    if desired.cmpeq(UVec2::ZERO).any() {
        return;
    }
    if node.image != *image {
        node.image = image.clone();
    }
    resize_render_target(
        images,
        image,
        desired,
        q_camera.single_mut().ok().map(|(_, projection)| projection),
    );
}

/// The Map camera's rotation for an orbit's yaw `theta` and pitch `phi`:
/// its back axis points along [`orbit_eye`], and its up axis stays
/// defined at both poles, where `looking_at(.., Vec3::Y)` degenerates and
/// rolls the view.
pub(crate) fn map_camera_rotation(theta: f32, phi: f32) -> Quat {
    Quat::from_rotation_y(theta) * Quat::from_rotation_x(-phi)
}

/// Drive the map camera transform from the orbit output. The orbit `center` is
/// the focus point `viewer_pan_*` moves (seeded to the player ship on open,
/// re-framed by `viewer_reframe`); this system must NOT overwrite it, or a pan
/// would snap back every frame.
pub(crate) fn drive_map_camera(
    mut q_camera: Query<(&mut Transform, &MapOrbit), With<MapCameraMarker>>,
) {
    let Ok((mut transform, orbit)) = q_camera.single_mut() else {
        return;
    };
    let eye = orbit.center + orbit_eye(orbit.radius, orbit.theta, orbit.phi);
    *transform =
        Transform::from_translation(eye).with_rotation(map_camera_rotation(orbit.theta, orbit.phi));
}

/// The point the map frames: the selected contact if one is picked, else the
/// player ship.
pub(crate) fn focus_point(contacts: &MapContacts, selected: Option<Entity>) -> Vec3 {
    selected
        .and_then(|sel| {
            contacts
                .collect()
                .into_iter()
                .find(|c| c.entity == sel)
                .map(|c| c.world_pos)
        })
        .unwrap_or_else(|| contacts.focus())
}

/// When a NEW contact is selected, snap the orbit center onto it once (so the
/// map + rings recenter on it); after that a pan is free to move away. The world
/// goes on behind the open map, so the center moves along with the contact, or
/// with the player ship when none is picked, and a pan keeps its offset. Every
/// frame keep the ring/hub anchor sitting on the current center.
pub(crate) fn map_focus_follow(
    mut runtime: ResMut<MapRuntime>,
    contacts: MapContacts,
    mut q_camera: Query<&mut MapOrbit, With<MapCameraMarker>>,
    mut q_anchor: Query<&mut Transform, (With<MapFocusAnchor>, Without<MapFocusHub>)>,
    mut q_hub: Query<&mut Transform, With<MapFocusHub>>,
) {
    if !runtime.active || runtime.chart {
        return;
    }
    let Ok(mut orbit) = q_camera.single_mut() else {
        return;
    };
    if runtime.selected != runtime.focused_on {
        if let Some(sel) = runtime.selected {
            if let Some(pos) = contacts
                .collect()
                .into_iter()
                .find(|c| c.entity == sel)
                .map(|c| c.world_pos)
            {
                orbit.center = pos;
            }
        }
        runtime.focused_on = runtime.selected;
        runtime.carried_by = None;
    }
    let carrier = runtime
        .selected
        .and_then(|selected| {
            contacts
                .collect()
                .into_iter()
                .find(|contact| contact.entity == selected)
                .map(|contact| (selected, contact.world_pos))
        })
        .or_else(|| contacts.player_frame());
    if let (Some((carrier, now)), Some((before, then))) = (carrier, runtime.carried_by) {
        if carrier == before && now != then {
            orbit.center += now - then;
        }
    }
    runtime.carried_by = carrier;
    if let Ok(mut anchor) = q_anchor.single_mut() {
        anchor.translation = orbit.center;
    }
    // The hub says how big the thing you are looking at IS, not how big a hub
    // is: a fixed 16 m sphere buried the skiff it marked and vanished inside
    // the planetoid it marked.
    if let Ok(mut hub) = q_hub.single_mut() {
        let radius = runtime
            .focused_on
            .and_then(|focused| contacts.radius_of(focused))
            .unwrap_or(0.0)
            .max(MAP_HUB_MIN.to_engine());
        hub.scale = Vec3::splat(radius);
    }
}

/// Read mouse + actions while the map owns the screen: RMB-drag look and wheel
/// zoom are raw pointer gestures; everything else is a named action -
/// `viewer_pan_*`, `viewer_orbit_*`, `viewer_reframe`, `viewer_next` /
/// `viewer_prev`, and `map_goto`. The GOTO button's request joins `map_goto`
/// here, so both pass the same checks; the CANCEL button's request ends the
/// player's GOTO here too. In the chart view GOTO flies to the selected
/// station or cell ([`chart_goto`]).
#[expect(
    clippy::too_many_arguments,
    reason = "the input, the camera, the ship, its dock and the chart it flies to"
)]
pub(crate) fn map_input(
    mut input: NovaOsAppInput,
    mut runtime: ResMut<MapRuntime>,
    contacts: MapContacts,
    mut commands: Commands,
    mut q_camera: Query<(&mut MapOrbit, &Transform), With<MapCameraMarker>>,
    (q_ship, q_route): (
        Query<(Option<&Autopilot>, Option<&TravelLock>, Option<&Waypoint>)>,
        Query<(&Autopilot, &FlightPrediction)>,
    ),
    time: Res<Time<Fixed>>,
    q_docked: Query<&DockedShip>,
    q_connections: Query<&DockingConnection>,
    q_panel: Query<&Hovered, With<MapPanelMarker>>,
    chart_world: ChartWorld,
) {
    // Taken before the gate: a request the map cannot act on now is dropped,
    // not held for a later frame.
    let button_goto = std::mem::take(&mut runtime.goto_requested);
    let button_cancel = std::mem::take(&mut runtime.cancel_requested);
    // Only touch input while the map owns the screen; at the terminal the mouse
    // and keys belong to the prompt (history scroll, PageUp/PageDown, etc.).
    let Some((motion_delta, wheel_delta)) = input.active_pointer(InterfacePaneType::Map) else {
        return;
    };
    let dt = input.dt();

    if let Ok((mut orbit, transform)) = q_camera.single_mut() {
        // Turn, tilt and RMB-drag are the shared viewer's feel, not the map's.
        let gesture = OrbitGesture::read(&input, motion_delta);
        if !gesture.is_idle() {
            let (theta, phi) = gesture.apply_map(dt, orbit.theta, orbit.phi);
            orbit.theta = theta;
            orbit.phi = phi;
        }
        // Wheel zooms the focus distance, out to what the live scene needs:
        // a fixed ceiling left a contact 20 km out permanently off the map.
        // The GOTO route counts with the contacts, since a route to a body
        // the Map does not plot runs past every contact.
        // A notch over the panel scrolls it instead (`scroll_map_panel`).
        let over_panel = q_panel.iter().any(Hovered::get);
        if wheel_delta != 0.0 && !over_panel {
            let reach = if runtime.chart {
                MAP_CHART_RADIUS_MAX
            } else {
                let route = contacts
                    .player_frame()
                    .and_then(|(player, from)| {
                        let (autopilot, prediction) = q_route.get(player).ok()?;
                        matches!(
                            autopilot.action,
                            AutopilotAction::Goto { .. } | AutopilotAction::GotoPos { .. }
                        )
                        .then(|| map_route_vertices(from, prediction, &time))
                    })
                    .unwrap_or_default();
                map_radius_max(
                    map_spread(&contacts, orbit.center).max(route_spread(&route, orbit.center)),
                )
            };
            orbit.radius = zoom_radius(orbit.radius, wheel_delta, MAP_RADIUS_MIN, reach);
        }
        // The pan actions move the focus RELATIVE TO THE MAP VIEW (the camera's
        // heading on the ground plane), not the ship: right goes screen-right,
        // forward up the screen from above and down it from below.
        let mut pan = Vec2::ZERO;
        if input.pressed("viewer_pan_forward") {
            pan.y += 1.0;
        }
        if input.pressed("viewer_pan_back") {
            pan.y -= 1.0;
        }
        if input.pressed("viewer_pan_left") {
            pan.x -= 1.0;
        }
        if input.pressed("viewer_pan_right") {
            pan.x += 1.0;
        }
        if pan != Vec2::ZERO {
            // The right axis stays horizontal at every pitch; the view axis
            // has no heading at the poles.
            let right = *transform.right();
            let forward = Vec3::Y.cross(right);
            let speed = orbit.radius * 0.8 * dt;
            orbit.center += (forward * pan.y + right * pan.x) * speed;
        }
        // Sectors layers step once per key press, independent of held pan.
        if let (true, Some(extent)) = (runtime.chart, chart_world.extent.as_deref()) {
            let step = i32::from(input.just_pressed("map_layer_up"))
                - i32::from(input.just_pressed("map_layer_down"));
            step_chart_layer(&mut runtime, Some(orbit.reborrow()), step, &extent.0);
        }
        if input.just_pressed("viewer_reframe") {
            reset_map_view(
                &mut runtime,
                &mut orbit,
                &contacts,
                chart_world.extent.as_deref(),
            );
        }
    }

    // Cancel the player's GOTO: CANCEL, whatever became of its target, or
    // GOTO on what the GOTO already flies to: the contact in the contact
    // view, the waypoint's mark in the chart. The travel lock clears only
    // while it names the cancelled target; a lock the pilot holds on another
    // body stays. A `GotoPos` is the player's GOTO only while a waypoint
    // names it: a scenario's move order is not the Map's to end.
    let goto_pressed = input.just_pressed("map_goto") || button_goto;
    let flying = contacts
        .player_frame()
        .and_then(|(player, _)| match q_ship.get(player) {
            Ok((Some(autopilot), travel, waypoint)) => match autopilot.action {
                AutopilotAction::Goto { target } => Some((player, Some(target), travel, waypoint)),
                AutopilotAction::GotoPos { .. } if waypoint.is_some() => {
                    Some((player, None, travel, waypoint))
                }
                _ => None,
            },
            _ => None,
        });
    let toggled = goto_pressed
        && flying.is_some_and(|(_, target, _, waypoint)| {
            if runtime.chart {
                waypoint.is_some_and(|waypoint| {
                    runtime.chart_selected.as_ref() == Some(&waypoint_chart_mark(&waypoint.target))
                })
            } else {
                target.is_some() && runtime.selected == target
            }
        });
    if let Some((player, target, travel, _)) = flying.filter(|_| button_cancel || toggled) {
        let mut ship = commands.entity(player);
        ship.remove::<(Autopilot, Waypoint)>();
        if target.is_some() && travel.is_some_and(|travel| travel.0 == target) {
            ship.insert(TravelLock(None));
        }
    }

    // The chart view selects by its own labels and flies to its own marks.
    if runtime.chart {
        if goto_pressed && !toggled {
            if let Some((player, _)) = contacts.player_frame() {
                let partner = q_docked
                    .get(player)
                    .ok()
                    .and_then(|docked| q_connections.get(docked.connection).ok());
                let mark = runtime.chart_selected.clone();
                chart_goto(
                    &mut commands,
                    &mut runtime,
                    &chart_world,
                    player,
                    mark.as_ref(),
                    partner,
                );
            }
        }
        return;
    }

    // Cycle selection.
    let list = contacts.collect();
    if !list.is_empty() {
        let forward = input.just_pressed("viewer_next");
        let backward = input.just_pressed("viewer_prev");
        if forward || backward {
            let current = runtime
                .selected
                .and_then(|sel| list.iter().position(|c| c.entity == sel));
            if let Some(next) = cycle_index(current, list.len(), forward) {
                runtime.selected = Some(list[next].entity);
            }
        }
    }

    // GOTO on the selected contact (skip own ship), or onto it from the GOTO
    // flown to another. Sets a flight autopilot and the travel lock on the
    // player ship directly - this intentionally bypasses the normal GOTO
    // capability check (fine for the PoC nav computer). Docked without the
    // helm, the GOTO waits: `autopilot_system` holds a hull that does not
    // drive its pair, so the trip starts at the undock. The docked partner
    // moves with the pair, so a trip to it never closes: its GOTO is hidden,
    // and the key on it is refused with the deny cue. The destination line
    // and the GOTO tag on the target show a set GOTO.
    if goto_pressed && !toggled {
        if let (Some(sel), Some((player, _))) = (runtime.selected, contacts.player_frame()) {
            if let Some(contact) = list.iter().find(|c| c.entity == sel) {
                if contact.kind != MapContactKind::OwnShip {
                    let partner = q_docked
                        .get(player)
                        .ok()
                        .and_then(|docked| q_connections.get(docked.connection).ok())
                        .is_some_and(|connection| connection.joins(sel));
                    if partner {
                        runtime.cue.raise(ActionOutcomeType::Refused);
                    } else {
                        commands.entity(player).insert((
                            Autopilot::engage(AutopilotAction::Goto { target: sel }),
                            TravelLock(Some(sel)),
                        ));
                    }
                }
            }
        }
    }
}

/// What a chart GOTO resolves its mark from: the chart, the cell edge, the
/// frozen ledger and the live stations; and the extent the Sectors view
/// steps and frames over.
#[derive(SystemParam)]
pub(crate) struct ChartWorld<'w, 's> {
    chart: Res<'w, Chart>,
    /// Absent over a fixed scene, which has no chart to fly to.
    edge: Option<Res<'w, ChartSectorEdge>>,
    /// The cells the Sectors view draws; present with `edge`.
    extent: Option<Res<'w, ChartExtent>>,
    /// Absent until a streamed world arms its ledger; an absent ledger holds
    /// no record.
    frozen: Option<Res<'w, FrozenSectors>>,
    stations: Query<
        'w,
        's,
        (Entity, &'static GeneratedBodyId, &'static GlobalTransform),
        With<StationMarker>,
    >,
}

/// The chart mark a waypoint target is drawn as.
pub(crate) fn waypoint_chart_mark(target: &WaypointTargetType) -> MapChartMarkType {
    match target {
        WaypointTargetType::Station(id) => MapChartMarkType::Station(id.clone()),
        WaypointTargetType::Sector(coord) => MapChartMarkType::Cell(*coord),
    }
}

/// The chart GOTO on `mark`. A live station flies a `Goto` of it with the
/// travel lock on it at once; a station out of the window and a cell fly
/// `GotoPos` at the mark [`waypoint_mark`] resolves. Either way the player
/// ship wears the [`Waypoint`]. The docked partner moves with the pair,
/// and a mark that does not resolve is a broken chart: each plays the deny cue and sets nothing, and a fault logs why.
fn chart_goto(
    commands: &mut Commands,
    runtime: &mut MapRuntime,
    world: &ChartWorld,
    player: Entity,
    mark: Option<&MapChartMarkType>,
    partner: Option<&DockingConnection>,
) {
    let Some(mark) = mark else {
        return;
    };
    let target = match mark {
        MapChartMarkType::Station(id) => WaypointTargetType::Station(id.clone()),
        MapChartMarkType::Cell(coord) => WaypointTargetType::Sector(*coord),
    };
    let Some(edge) = world.edge.as_deref().copied() else {
        runtime.cue.raise(ActionOutcomeType::Refused);
        return;
    };
    if let WaypointTargetType::Station(id) = &target {
        if let Some((station, _, transform)) =
            world.stations.iter().find(|(_, found, _)| *found == id)
        {
            if partner.is_some_and(|connection| connection.joins(station)) {
                runtime.cue.raise(ActionOutcomeType::Refused);
                return;
            }
            commands.entity(player).insert((
                Waypoint {
                    target,
                    mark: transform.translation(),
                },
                Autopilot::engage(AutopilotAction::Goto { target: station }),
                TravelLock(Some(station)),
            ));
            return;
        }
    }
    let empty = FrozenSectors::default();
    let frozen = world.frozen.as_deref().unwrap_or(&empty);
    match waypoint_mark(&target, &world.chart, frozen, edge) {
        Ok(mark) => {
            commands.entity(player).insert((
                Waypoint { target, mark },
                Autopilot::engage(AutopilotAction::GotoPos { position: mark }),
            ));
        }
        Err(fault) => {
            error!("nova_interface: chart GOTO refused: {fault}");
            runtime.cue.raise(ActionOutcomeType::Refused);
        }
    }
}

/// Project each contact through the map camera into the viewport and keep a
/// clickable UI blip per contact in sync: position, relation tint, the
/// selection border, its [`MapBlipLabel`]'s code and whether it shows. Writes
/// only on a change, so still blips stay unchanged for the UI layout.
#[expect(
    clippy::too_many_arguments,
    reason = "blips, their parts and the scene"
)]
pub(crate) fn project_map_blips(
    mut commands: Commands,
    mut runtime: ResMut<MapRuntime>,
    icons: Res<InterfaceIcons>,
    contacts: MapContacts,
    q_camera: Query<(&Camera, &GlobalTransform), With<MapCameraMarker>>,
    q_viewport: Query<(Entity, &ComputedNode), With<MapViewportMarker>>,
    mut q_blip: Query<(
        &mut MapBlip,
        &mut Node,
        &mut Visibility,
        &mut ThemedBorder,
        &mut ZIndex,
        &Children,
    )>,
    mut q_tint: Query<&mut ThemedImageTint>,
    mut q_label: Query<(&mut Visibility, &Children), (With<MapBlipLabel>, Without<MapBlip>)>,
    mut q_text: Query<&mut Text>,
) {
    if !runtime.active {
        return;
    }
    let (Ok((camera, cam_gt)), Ok((viewport, computed))) = (q_camera.single(), q_viewport.single())
    else {
        return;
    };
    // The camera re-derives its target size in `PostUpdate`, so in the frame
    // the target reconciler resizes the image it still projects into the old
    // size. On open that is the small placeholder: every point lands in the
    // top-left corner and passes the bounds filter below. A viewport that is
    // not laid out yet measures zero and never matches. Only position and
    // visibility wait for it; new blips still spawn hidden, so the legend
    // does not wait.
    let stale_camera = camera.physical_target_size() != Some(computed.size().round().as_uvec2());
    // The scene camera draws into an image whose pixels ARE the viewport
    // node's physical pixels, so it answers in physical pixels while `Node`
    // asks for logical ones. Do the conversion once, here.
    let to_logical = computed.inverse_scale_factor();
    let size = computed.size() * to_logical;
    let list = contacts.collect();

    let mut seen = bevy::platform::collections::HashSet::new();
    for contact in &list {
        seen.insert(contact.entity);
        let Some(&blip) = runtime.blips.get(&contact.entity) else {
            let id = spawn_blip(&mut commands, viewport, contact, &icons);
            runtime.blips.insert(contact.entity, id);
            continue;
        };
        let Ok((mut marker, mut node, mut vis, mut border, mut z, children)) = q_blip.get_mut(blip)
        else {
            continue;
        };
        if runtime.chart {
            vis.set_if_neq(Visibility::Hidden);
        } else if !stale_camera {
            let projected = camera
                .world_to_viewport(cam_gt, contact.world_pos)
                .ok()
                .map(|p| p * to_logical)
                .filter(|p| p.x >= 0.0 && p.y >= 0.0 && p.x <= size.x && p.y <= size.y);
            match projected {
                Some(p) => {
                    let (left, top) = (
                        Val::Px(p.x - MAP_BLIP_PX * 0.5),
                        Val::Px(p.y - MAP_BLIP_PX * 0.5),
                    );
                    if node.left != left || node.top != top {
                        node.left = left;
                        node.top = top;
                    }
                    vis.set_if_neq(Visibility::Inherited);
                }
                None => {
                    vis.set_if_neq(Visibility::Hidden);
                }
            }
        }
        // A ship can change sides while the map is open.
        if marker.kind != contact.kind {
            marker.kind = contact.kind;
            for child in children.iter() {
                if let Ok(mut tint) = q_tint.get_mut(child) {
                    tint.color = contact.kind.color();
                }
            }
        }
        let selected = runtime.selected == Some(contact.entity);
        let (color, alpha) = blip_border(selected);
        if border.color != color || border.alpha != alpha {
            border.color = color;
            border.alpha = alpha;
        }
        let labelled = selected || contact.kind != MapContactKind::Terrain;
        let label = if labelled {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        // A shown label draws over the unlabelled rocks around it, and the
        // selection over everything, so a belt cannot cover the code you read.
        let order = ZIndex(i32::from(labelled) + i32::from(selected));
        if *z != order {
            *z = order;
        }
        let recode = marker.code != contact.code;
        if recode {
            marker.code.clone_from(&contact.code);
        }
        for child in children.iter() {
            if let Ok((mut visibility, texts)) = q_label.get_mut(child) {
                visibility.set_if_neq(label);
                if recode {
                    for text in texts.iter() {
                        if let Ok(mut text) = q_text.get_mut(text) {
                            text.0.clone_from(&contact.code);
                        }
                    }
                }
            }
        }
    }

    // Drop blips whose contact vanished.
    let stale: Vec<Entity> = runtime
        .blips
        .keys()
        .copied()
        .filter(|c| !seen.contains(c))
        .collect();
    for contact in stale {
        if let Some(blip) = runtime.blips.remove(&contact) {
            commands.entity(blip).try_despawn();
        }
    }
}

/// Thickness of the GOTO route stroke, in logical px.
pub(crate) const MAP_ROUTE_PX: f32 = 2.0;
/// Most segments the GOTO route draws: the size of the pooled stroke nodes.
pub(crate) const MAP_ROUTE_SEGMENTS: usize = 32;
/// Height of the `GOTO` tag over the target blip, in logical px.
pub(crate) const MAP_GOTO_MARKER_PX: f32 = 18.0;

/// Draw the player's predicted GOTO path and the `GOTO` tag over its target,
/// through the same camera projection as the blips.
///
/// The tag follows the live `Autopilot` GOTO target, not the selection, the
/// travel lock or the prediction, so it hides when the GOTO is cancelled,
/// arrives or is replaced by another order, and a target the map does not plot
/// draws nothing. The route is the GOTO's [`FlightPrediction`] and nothing
/// else: it starts at the player blip, skips the points `Time<Fixed>` has
/// already flown past, and follows the predicted centre of mass to the point
/// the leg arrives at, decimated to at most [`MAP_ROUTE_SEGMENTS`] strokes.
/// With no prediction yet, or every point flown, it draws nothing. Each stroke
/// is clipped before it is sized and rotated so it stays in the viewport.
/// Spawns the strokes and the tag under the viewport on first run.
#[expect(
    clippy::too_many_arguments,
    reason = "the route strokes, the marker, the prediction and the scene"
)]
#[expect(
    clippy::type_complexity,
    reason = "the route strokes and the marker are two disjoint node queries"
)]
pub(crate) fn project_map_route(
    mut commands: Commands,
    runtime: Res<MapRuntime>,
    contacts: MapContacts,
    time: Res<Time<Fixed>>,
    q_autopilot: Query<(&Autopilot, Option<&FlightPrediction>, Option<&Waypoint>)>,
    q_camera: Query<(&Camera, &GlobalTransform), With<MapCameraMarker>>,
    q_viewport: Query<(Entity, &ComputedNode), With<MapViewportMarker>>,
    mut q_line: Query<
        (&mut Node, &mut UiTransform, &mut Visibility),
        (With<MapRouteLine>, Without<MapGotoMarker>),
    >,
    mut q_marker: Query<(&mut Node, &mut Visibility), (With<MapGotoMarker>, Without<MapRouteLine>)>,
    q_chart_label: Query<
        (&MapChartLabel, &Node, &ComputedNode, &Visibility),
        (Without<MapGotoMarker>, Without<MapRouteLine>),
    >,
) {
    if !runtime.active {
        return;
    }
    let (Ok((camera, cam_gt)), Ok((viewport, computed))) = (q_camera.single(), q_viewport.single())
    else {
        return;
    };
    let Ok((mut marker, mut marker_vis)) = q_marker.single_mut() else {
        spawn_map_route(&mut commands, viewport);
        return;
    };
    // `to` is where the tag goes: the target's blip, or the mark. A GOTO on a
    // target the Map does not plot (a scenario beacon) has no tag, but its
    // route is still the predicted flight.
    let flight = contacts.player_frame().and_then(|(player, from)| {
        let (autopilot, prediction, waypoint) = q_autopilot.get(player).ok()?;
        let to = match autopilot.action {
            AutopilotAction::Goto { target } => contacts
                .collect()
                .into_iter()
                .find(|contact| contact.entity == target)
                .map(|contact| contact.world_pos),
            AutopilotAction::GotoPos { position } => Some(position),
            _ => return None,
        };
        Some((from, to, prediction, waypoint))
    });

    // The chart view draws in its own frame, where the route has no place:
    // its tag sits on the row of the label of the waypoint's mark, a label
    // the chart stacked this frame, past its right edge. Above the label it
    // ran into the cell coordinate at the tile corner.
    if runtime.chart {
        for (_, _, mut line_vis) in &mut q_line {
            line_vis.set_if_neq(Visibility::Hidden);
        }
        let tagged = flight
            .and_then(|(.., waypoint)| waypoint)
            .map(|waypoint| waypoint_chart_mark(&waypoint.target))
            .and_then(|mark| {
                q_chart_label.iter().find(|(label, .., visibility)| {
                    label.mark.as_ref() == Some(&mark) && **visibility != Visibility::Hidden
                })
            });
        match tagged.and_then(|(_, node, laid_out, _)| match (node.left, node.top) {
            (Val::Px(left), Val::Px(top)) => Some((
                left + laid_out.size().x * laid_out.inverse_scale_factor() + metrics::GAP_S,
                top,
            )),
            _ => None,
        }) {
            Some((left, top)) => {
                let (left, top) = (Val::Px(left), Val::Px(top));
                if marker.left != left || marker.top != top {
                    marker.left = left;
                    marker.top = top;
                }
                marker_vis.set_if_neq(Visibility::Inherited);
            }
            None => {
                marker_vis.set_if_neq(Visibility::Hidden);
            }
        }
        return;
    }
    let goto = flight.map(|(from, to, prediction, _)| (from, to, prediction));
    // The same stale-target rule as the blips: the route must meet them.
    let stale_camera = camera.physical_target_size() != Some(computed.size().round().as_uvec2());
    if goto.is_some() && stale_camera {
        return;
    }
    let to_logical = computed.inverse_scale_factor();
    let project = |world: Vec3| {
        camera
            .world_to_viewport(cam_gt, world)
            .ok()
            .map(|p| p * to_logical)
    };

    // The tag sits on the target tile's top edge, so it never covers the tile
    // or the code label beside it, and on a `GotoPos` mark where the leg
    // rests. It follows the target even when the route misses the viewport.
    match goto.and_then(|(_, to, _)| to.and_then(project)) {
        Some(to) => {
            let (left, top) = (
                Val::Px(to.x - MAP_BLIP_PX * 0.5),
                Val::Px(to.y - MAP_BLIP_PX * 0.5 - MAP_GOTO_MARKER_PX),
            );
            if marker.left != left || marker.top != top {
                marker.left = left;
                marker.top = top;
            }
            marker_vis.set_if_neq(Visibility::Inherited);
        }
        None => {
            marker_vis.set_if_neq(Visibility::Hidden);
        }
    }

    // The path from the player blip through the points still ahead of the
    // ship (`map_route_vertices`). The points are the predicted centre of
    // mass but the blip is the root origin, so the first stroke is an
    // icon-to-COM connector, not a predicted path: on a hull whose centre of
    // mass sits off its origin it can kink.
    let vertices = goto
        .and_then(|(from, _, prediction)| Some(map_route_vertices(from, prediction?, &time)))
        .unwrap_or_default();
    let size = computed.size() * to_logical;
    // A vertex behind the camera does not project, so both strokes that meet
    // it are dropped: a close orbit can show a gap, never a wrong stroke.
    let mut strokes = vertices.windows(2).filter_map(|pair| {
        let (from, to) =
            clip_route_segment(project(pair[0])?, project(pair[1])?, size, MAP_ROUTE_PX)?;
        let span = to - from;
        let length = span.length();
        (length.is_finite() && length > f32::EPSILON).then_some((from, span, length))
    });
    for (mut line, mut transform, mut line_vis) in &mut q_line {
        let Some((from, span, length)) = strokes.next() else {
            line_vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        // `UiTransform` rotates a horizontal bar about its centre, clockwise
        // in screen space, so the angle is read with y down.
        let mid = from + span * 0.5;
        let (left, top, width) = (
            Val::Px(mid.x - length * 0.5),
            Val::Px(mid.y - MAP_ROUTE_PX * 0.5),
            Val::Px(length),
        );
        if line.left != left || line.top != top || line.width != width {
            line.left = left;
            line.top = top;
            line.width = width;
        }
        let rotation = Rot2::radians(span.y.atan2(span.x));
        if transform.rotation != rotation {
            transform.rotation = rotation;
        }
        line_vis.set_if_neq(Visibility::Inherited);
    }
}

/// The GOTO route the Map draws for a ship at `from` flying `prediction`:
/// the ship, then the predicted points still ahead of it, decimated to the
/// route's strokes. Point `i` is the state `i` sample intervals after the
/// seed, except the last, which is at the off-grid tick the leg ends at.
/// Empty once every point is flown. [`map_input`] reads the same vertices
/// for the zoom reach, so the wheel reaches the end the Map draws.
pub(crate) fn map_route_vertices(
    from: Vec3,
    prediction: &FlightPrediction,
    time: &Time<Fixed>,
) -> Vec<Vec3> {
    let flown = prediction.seed_age(time.elapsed()).as_secs_f32();
    let last = prediction.points.len().saturating_sub(1);
    let ahead: Vec<Vec3> = prediction
        .points
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            let at = if *i == last {
                prediction.final_point_time
            } else {
                *i as f32 * prediction.sample_interval
            };
            at > flown
        })
        .map(|(_, point)| *point)
        .collect();
    if ahead.is_empty() {
        return Vec::new();
    }
    let path = std::iter::once(from).chain(ahead).collect::<Vec<_>>();
    decimate_path(&path, MAP_ROUTE_SEGMENTS + 1)
}

/// Clip a logical-pixel route segment to a `size` viewport inset by half of
/// `stroke_px`, so a stroke drawn along the result stays inside the viewport.
/// A rotated UI node can escape the parent's clip even if its drawn pixels do
/// not, so callers bound the drawn endpoints before deriving size and rotation.
/// Returns `None` when the segment misses the inset viewport, an input is not
/// finite, or the viewport is too small for the stroke.
fn clip_route_segment(from: Vec2, to: Vec2, size: Vec2, stroke_px: f32) -> Option<(Vec2, Vec2)> {
    let inset = stroke_px * 0.5;
    let max = size - Vec2::splat(inset);
    if !size.is_finite() || !from.is_finite() || !to.is_finite() || max.min_element() <= inset {
        return None;
    }
    // Liang-Barsky against the four inset edges.
    let span = to - from;
    let mut enter = 0.0_f32;
    let mut exit = 1.0_f32;
    for (p, q) in [
        (-span.x, from.x - inset),
        (span.x, max.x - from.x),
        (-span.y, from.y - inset),
        (span.y, max.y - from.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                enter = enter.max(t);
            } else {
                exit = exit.min(t);
            }
        }
    }
    if enter >= exit || !enter.is_finite() || !exit.is_finite() {
        return None;
    }
    Some((from + span * enter, from + span * exit))
}

/// Spawn the hidden route strokes and `GOTO` tag under the viewport, below the
/// blips (which sit at `ZIndex` 0 and up), and out of picking.
fn spawn_map_route(commands: &mut Commands, viewport: Entity) {
    for _ in 0..MAP_ROUTE_SEGMENTS {
        commands.spawn((
            MapRouteLine,
            Node {
                position_type: PositionType::Absolute,
                height: Val::Px(MAP_ROUTE_PX),
                ..default()
            },
            UiTransform::default(),
            Visibility::Hidden,
            ZIndex(-1),
            Pickable::IGNORE,
            BackgroundColor(Color::NONE),
            ThemedFill::alpha(UiColorType::Accent, 0.8),
            ChildOf(viewport),
        ));
    }
    commands.spawn((
        MapGotoMarker,
        Name::new("MapGotoTag"),
        Node {
            position_type: PositionType::Absolute,
            height: Val::Px(MAP_GOTO_MARKER_PX),
            padding: UiRect::horizontal(Val::Px(metrics::GAP_S)),
            border: UiRect::all(Val::Px(BORDER_W)),
            align_items: AlignItems::Center,
            ..default()
        },
        Visibility::Hidden,
        ZIndex(-1),
        Pickable::IGNORE,
        BackgroundColor(Color::NONE),
        ThemedFill::alpha(UiColorType::Background, 0.85),
        BorderColor::all(Color::NONE),
        ThemedBorder::alpha(UiColorType::Accent, 1.0),
        ThemedRadius::control(),
        ChildOf(viewport),
        children![(text("GOTO", TextRole::Heading), Pickable::IGNORE)],
    ));
}

/// Colour and alpha of a blip tile's border. An unselected tile keeps a faint
/// edge so it reads against a bright body behind it; the selection is a full
/// accent edge, and its label also shows on an asteroid, so it does not rely
/// on colour alone.
fn blip_border(selected: bool) -> (UiColorType, f32) {
    if selected {
        (UiColorType::Accent, 1.0)
    } else {
        (UiColorType::TextSecondary, 0.20)
    }
}

/// Edge of a map blip tile, in logical px.
pub(crate) const MAP_BLIP_PX: f32 = 22.0;
/// Border width of a map blip tile, in logical px.
pub(crate) const MAP_BLIP_BORDER_PX: f32 = 2.0;

/// A clickable contact tile over the viewport: the body icon in its relation
/// colour on a dark tile, and its code to the right. The border marks the
/// selection.
pub(crate) fn spawn_blip(
    commands: &mut Commands,
    viewport: Entity,
    contact: &MapContact,
    icons: &InterfaceIcons,
) -> Entity {
    let blip = commands
        .spawn((
            MapBlip {
                contact: contact.entity,
                body: contact.body,
                kind: contact.kind,
                code: contact.code.clone(),
            },
            Button,
            // The selected blip again changes nothing, so the handler cues.
            ButtonCueType::Owned,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(MAP_BLIP_PX),
                height: Val::Px(MAP_BLIP_PX),
                border: UiRect::all(Val::Px(MAP_BLIP_BORDER_PX)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            // Hidden until the first projection places it.
            Visibility::Hidden,
            BackgroundColor(Color::NONE),
            ThemedFill::alpha(UiColorType::Background, 0.75),
            BorderColor::all(Color::NONE),
            {
                let (color, alpha) = blip_border(false);
                ThemedBorder::alpha(color, alpha)
            },
            ThemedRadius::control(),
            children![icon_node(
                icons.body(contact.body),
                contact.kind.color(),
                MAP_BLIP_PX - 6.0,
            )],
        ))
        // Selection goes through the Button `Activate` event, not `Interaction`
        // polling.
        .observe(on_map_blip_click)
        .id();
    // The label is a child, so a click on it bubbles to the blip `Button`.
    // `project_map_blips` hides it on an unselected asteroid.
    // `left` is measured from the tile's padding edge, inside its border, so
    // backing it off by the border lands the label on the tile's outer edge
    // and tile and label are one unbroken hit target.
    commands.spawn((
        MapBlipLabel,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(MAP_BLIP_PX - MAP_BLIP_BORDER_PX),
            top: Val::Px(MAP_BLIP_PX * 0.5 - 10.0),
            padding: view_label_pad(),
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedFill::alpha(UiColorType::Background, 0.85),
        ThemedRadius::control(),
        ChildOf(blip),
        // The blip carries its unique CODE, not the freeform name, so the
        // label you read is the label the contact panel shows.
        children![text(&contact.code, TextRole::Body)],
    ));
    commands.entity(viewport).add_child(blip);
    blip
}

/// Select a contact when its blip button is activated (click or keyboard
/// activation), with one click if the selection changes.
pub(crate) fn on_map_blip_click(
    activate: On<Activate>,
    q_blip: Query<&MapBlip>,
    mut runtime: ResMut<MapRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if let Ok(blip) = q_blip.get(activate.entity) {
        if runtime.selected != Some(blip.contact) {
            runtime.selected = Some(blip.contact);
            play_menu_select(&mut commands, bank.as_deref());
        }
    }
}

/// Request a GOTO on the selection when the GOTO button is activated.
/// [`map_input`] takes the request with the `map_goto` key, so the button
/// passes the same checks.
pub(crate) fn on_map_goto_button(_activate: On<Activate>, mut runtime: ResMut<MapRuntime>) {
    runtime.goto_requested = true;
}

/// Request the player's GOTO cancelled when the CANCEL button is activated.
/// [`map_input`] takes the request.
pub(crate) fn on_map_cancel_button(_activate: On<Activate>, mut runtime: ResMut<MapRuntime>) {
    runtime.cancel_requested = true;
}

/// Where the player's GOTO flies: a target body, or a waypoint's mark.
#[derive(Clone, Copy, Debug, PartialEq)]
enum GotoLegType {
    /// A `Goto` of the body, plotted on the Map or not.
    Target(Entity),
    /// A waypoint's `GotoPos` at the mark.
    Mark(Vec3),
}

/// Write the panel foot from the selection and the player's GOTO: the
/// destination line names the live GOTO and its range in either view, Go to
/// is ready on a contact other than the own ship in the Local view and on a
/// station or a cell in the Sectors view, hidden on the docked partner and
/// on a Sectors mark it cannot fly to, and Stop shows only while a GOTO
/// flies. Rewrites the line and the gates only on a difference, so a held
/// selection writes nothing.
#[expect(
    clippy::too_many_arguments,
    reason = "the foot's line and buttons, and the autopilot, waypoint and dock they read"
)]
pub(crate) fn update_map_panel(
    mut runtime: ResMut<MapRuntime>,
    contacts: MapContacts,
    (chart, edge): (Res<Chart>, Option<Res<ChartSectorEdge>>),
    (q_autopilot, q_waypoint, q_goto_target): (
        Query<&Autopilot>,
        Query<&Waypoint>,
        Query<(&GlobalTransform, Option<&Name>)>,
    ),
    q_docked: Query<&DockedShip>,
    q_connections: Query<&DockingConnection>,
    mut q_destination: Query<(&mut Text, &mut ThemedText), With<MapDestinationLine>>,
    mut q_goto_button: Query<&mut VerbGate, (With<MapGotoButton>, Without<MapCancelButton>)>,
    mut q_cancel_button: Query<&mut VerbGate, (With<MapCancelButton>, Without<MapGotoButton>)>,
) {
    if !runtime.active {
        return;
    }
    let list = contacts.collect();
    let selected = runtime
        .selected
        .and_then(|sel| list.iter().find(|c| c.entity == sel));
    let player = contacts.player_frame();
    let waypoint = player.and_then(|(player, _)| q_waypoint.get(player).ok());
    // The player's GOTO: a `Goto` of a body, or a waypoint's `GotoPos` at
    // its mark. A `GotoPos` no waypoint names is a scenario's order, not a
    // GOTO the panel ends.
    let goto_target = player.and_then(|(player, from)| match q_autopilot.get(player) {
        Ok(Autopilot {
            action: AutopilotAction::Goto { target },
            ..
        }) => Some((GotoLegType::Target(*target), from)),
        Ok(Autopilot {
            action: AutopilotAction::GotoPos { position },
            ..
        }) if waypoint.is_some() => Some((GotoLegType::Mark(*position), from)),
        _ => None,
    });
    // A GOTO target is gone when it has no place in the world any more
    // (despawned: destroyed, streamed out), the rule `arrival_target` in
    // `nova_ship` disengages the autopilot on. Not being plotted is not gone:
    // a scenario beacon locked in flight is no contact but flies all the
    // same. A gone GOTO still reads as set, so Stop under it has something
    // to end: docked without the helm the autopilot is held, and nothing
    // notices a lost target until the undock. A waypoint reads its chart code
    // in either view, and the range to where the leg flies.
    let lost = || "GOTO LOST".to_string();
    let range =
        |from: Vec3, to: Vec3| nova_ui::units::distance(Meters::from_engine(from.distance(to)));
    let destination = match (goto_target, waypoint) {
        (Some((leg, from)), Some(waypoint)) => {
            let to = match leg {
                GotoLegType::Target(target) => q_goto_target
                    .get(target)
                    .ok()
                    .map(|(transform, _)| transform.translation()),
                GotoLegType::Mark(position) => Some(position),
            };
            match (waypoint.target.chart_code(&chart), to) {
                (Some(code), Some(to)) => format!("GOTO {code}  {}", range(from, to)),
                _ => lost(),
            }
        }
        (Some((GotoLegType::Target(target), from)), None) => match q_goto_target.get(target) {
            Ok((transform, name)) => {
                // A plotted target reads its blip's code; one the Map does
                // not plot reads its name, as the target inset does. An
                // unnamed one reads its range alone.
                let label = list
                    .iter()
                    .find(|c| c.entity == target)
                    .map(|contact| contact.code.clone())
                    .or_else(|| name.map(|name| name.as_str().to_string()));
                let range = range(from, transform.translation());
                match label {
                    Some(label) => format!("GOTO {label}  {range}"),
                    None => format!("GOTO {range}"),
                }
            }
            Err(_) => lost(),
        },
        _ => String::new(),
    };

    // The docked partner moves with the pair, so a GOTO to it never closes.
    let partner = contacts
        .player_frame()
        .and_then(|(player, _)| q_docked.get(player).ok())
        .and_then(|docked| q_connections.get(docked.connection).ok());
    // The Sectors view flies to a station or a cell, and to nothing over a
    // fixed scene, nor to the docked partner.
    let chart_flies = runtime.chart
        && edge.is_some()
        && match &runtime.chart_selected {
            Some(MapChartMarkType::Station(id)) => !list.iter().any(|contact| {
                partner.is_some_and(|connection| connection.joins(contact.entity))
                    && contacts
                        .generated
                        .get(contact.entity)
                        .is_ok_and(|found| found == id)
            }),
            Some(MapChartMarkType::Cell(_)) => true,
            _ => false,
        };
    let goto_gate = match selected {
        _ if chart_flies => VerbGate::Ready,
        _ if runtime.chart => VerbGate::Hidden,
        Some(contact) if partner.is_some_and(|connection| connection.joins(contact.entity)) => {
            VerbGate::Hidden
        }
        Some(contact) if contact.kind != MapContactKind::OwnShip => VerbGate::Ready,
        Some(_) => VerbGate::Disabled,
        None => VerbGate::Hidden,
    };
    let foot = MapFoot {
        destination,
        goto: goto_gate,
        stop: if goto_target.is_some() {
            VerbGate::Ready
        } else {
            VerbGate::Hidden
        },
    };
    for (mut text, mut themed) in &mut q_destination {
        if text.0 != foot.destination {
            text.0.clone_from(&foot.destination);
        }
        if themed.color != UiColorType::Accent {
            themed.color = UiColorType::Accent;
        }
    }
    for mut gate in &mut q_goto_button {
        if *gate != foot.goto {
            *gate = foot.goto.clone();
        }
    }
    for mut gate in &mut q_cancel_button {
        if *gate != foot.stop {
            *gate = foot.stop.clone();
        }
    }
    if runtime.foot != foot {
        runtime.foot = foot;
    }
}

/// Write each [`MapKeyChip`] button's chip with the key its action is
/// bound to, for the device the player pressed last. Repaints when the
/// bindings or the device change and on a new chip.
///
/// # Panics
///
/// When a chip names an action that is not registered in [`InputBindings`].
pub(crate) fn refresh_map_key_chips(
    bindings: Res<InputBindings>,
    device: Res<InputDeviceType>,
    q_new: Query<(), Added<MapKeyChip>>,
    q_chip: Query<(Entity, &MapKeyChip)>,
    q_children: Query<&Children>,
    mut q_label: Query<&mut Text, With<KeyChipLabel>>,
) {
    if !bindings.is_changed() && !device.is_changed() && q_new.is_empty() {
        return;
    }
    for (chip, MapKeyChip(action)) in &q_chip {
        let key = bindings
            .get(action)
            .unwrap_or_else(|| panic!("a map key chip names `{action}`, which is not registered"))
            .hint_display(*device);
        for node in q_children.iter_descendants(chip) {
            if let Ok(mut text) = q_label.get_mut(node) {
                if text.0 != key {
                    text.0.clone_from(&key);
                }
            }
        }
    }
}

/// Legend order: ships by relation, stations by relation, then rocks, planets
/// and nav points.
fn legend_rank((body, kind): (BodyIconType, MapContactKind)) -> (usize, usize) {
    (body as usize, kind.code_slot())
}

/// The legend word of a body drawn in a relation.
fn legend_label((body, kind): (BodyIconType, MapContactKind)) -> &'static str {
    match (body, kind) {
        (BodyIconType::Ship, MapContactKind::OwnShip) => "Own ship",
        (BodyIconType::Ship, MapContactKind::Ally) => "Ally ship",
        (BodyIconType::Ship, MapContactKind::Enemy) => "Enemy ship",
        (BodyIconType::Ship, MapContactKind::Objective) => "Objective ship",
        (BodyIconType::Ship, _) => "Neutral ship",
        (BodyIconType::Station, MapContactKind::Ally) => "Ally station",
        (BodyIconType::Station, MapContactKind::Enemy) => "Enemy station",
        (BodyIconType::Station, MapContactKind::Objective) => "Objective station",
        (BodyIconType::Station, _) => "Neutral station",
        (BodyIconType::Asteroid | BodyIconType::Planet, MapContactKind::Objective) => {
            "Objective body"
        }
        (BodyIconType::Asteroid, _) => "Asteroid",
        (BodyIconType::Planet, _) => "Planet",
        (BodyIconType::Objective, _) => "Objective",
    }
}

/// Refill the map legend with one entry per body and relation the map plots,
/// when that set changes or the legend is new.
pub(crate) fn refresh_map_legend(
    mut commands: Commands,
    icons: Res<InterfaceIcons>,
    runtime: Res<MapRuntime>,
    q_blip: Query<&MapBlip>,
    q_legend: Query<(Entity, Ref<MapLegendMarker>)>,
    mut shown: Local<(bool, Vec<(BodyIconType, MapContactKind)>)>,
) {
    let Ok((legend, slot)) = q_legend.single() else {
        return;
    };
    let mut marks: Vec<(BodyIconType, MapContactKind)> =
        q_blip.iter().map(|blip| (blip.body, blip.kind)).collect();
    marks.sort_by_key(|mark| legend_rank(*mark));
    marks.dedup();
    if !slot.is_added() && shown.0 == runtime.chart && shown.1 == marks {
        return;
    }
    commands
        .entity(legend)
        .despawn_related::<Children>()
        .with_children(|legend| {
            if runtime.chart {
                spawn_chart_legend(legend, &icons);
                return;
            }
            for mark in &marks {
                legend.spawn(legend_entry()).with_children(|entry| {
                    entry.spawn(icon_node(
                        icons.body(mark.0),
                        mark.1.color(),
                        LEGEND_ICON_PX,
                    ));
                    entry.spawn((
                        text_toned(legend_label(*mark), TextRole::Label, UiColorType::TextMuted),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
    *shown = (runtime.chart, marks);
}

/// Put the Local view on its opening framing around the selected contact, or
/// the controlled hull with nothing picked: the switch back from Sectors
/// ([`switch_map_view`]) and [`reset_map_view`].
pub(crate) fn reframe_map(orbit: &mut MapOrbit, contacts: &MapContacts, runtime: &mut MapRuntime) {
    orbit.center = focus_point(contacts, runtime.selected);
    orbit.radius = map_radius_default(map_spread(contacts, orbit.center));
    orbit.theta = MAP_THETA_DEFAULT;
    orbit.phi = MAP_PHI_DEFAULT;
    runtime.focused_on = runtime.selected;
    runtime.carried_by = None;
}

/// Reset the view, by `viewer_reframe` or the Reframe button. Local drops the
/// contact selection and frames the controlled hull at the opening zoom, or
/// the world origin with none ([`MapContacts::focus`]). Sectors centres the
/// player's sector on its home layer ([`reframe_chart`]).
pub(crate) fn reset_map_view(
    runtime: &mut MapRuntime,
    orbit: &mut MapOrbit,
    contacts: &MapContacts,
    extent: Option<&ChartExtent>,
) {
    if runtime.chart {
        reframe_chart(runtime, orbit, extent);
    } else {
        runtime.selected = None;
        reframe_map(orbit, contacts, runtime);
    }
}

/// Reset the view ([`reset_map_view`]) when the Reframe button is activated.
pub(crate) fn on_map_reframe_button(
    _activate: On<Activate>,
    contacts: MapContacts,
    mut runtime: ResMut<MapRuntime>,
    extent: Option<Res<ChartExtent>>,
    mut q_camera: Query<&mut MapOrbit, With<MapCameraMarker>>,
) {
    if let Ok(mut orbit) = q_camera.single_mut() {
        reset_map_view(&mut runtime, &mut orbit, &contacts, extent.as_deref());
    }
}
