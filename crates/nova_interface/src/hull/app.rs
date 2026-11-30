//! The Hull page's layout: the Sections view (the 3D view, its overlays and
//! the side column) and the Catalogue view's page, the view switch, and the
//! handler that starts a plate repair job from the `SectionRepairCommand`
//! its key and the Repair verb raise.
//!
//! Touch this module when changing where the Hull page's parts stand or how
//! a repair starts.

use bevy::{
    input::mouse::MouseWheel,
    picking::hover::Hovered,
    prelude::*,
    ui::Pressed,
    ui_widgets::{Activate, Button},
};
use nova_gameplay::prelude::*;
use nova_ship::prelude::{RepairJobKey, ShipRepairJobs};
use nova_sound::prelude::*;
use nova_ui::{
    prelude::*,
    screen::drive_wheel_scroll,
    theme::{UiColorType, BORDER_W},
};

#[cfg(not(target_arch = "wasm32"))]
use super::rescue::spawn_hull_rescue;
use super::{
    catalogue::spawn_hull_catalogue,
    ghost::{
        on_hull_viewport_click, on_hull_viewport_enter, on_hull_viewport_leave,
        on_hull_viewport_move,
    },
    held::{spawn_hull_held_block, HullSelectionBlock},
    panel::{spawn_hull_section_panel, spawn_hull_summary},
    rebuild::{spawn_hull_missing, StationSite},
    repair_jobs::spawn_hull_repair_jobs,
    scene::*,
    sections::*,
};
use crate::{
    craft::side_panel,
    icons::{icon_node, InterfaceIcons, SectionIconType},
    pane::{
        legend_entry, spawn_pane_hints, view_split, viewport_node, LEGEND_ICON_PX, SHIP_KEY_HINTS,
        SHIP_POINTER_HINTS,
    },
};

/// Marks a Hull page node the wheel scrolls while the pointer is over it:
/// the side column, the parts table and the part detail.
#[derive(Component)]
pub(crate) struct HullScrollMarker;

/// Wheel-scroll the Hull page node under the pointer, through the shared
/// driver; `hull_input` leaves the camera zoom alone then. A wheel notch
/// over the Sections view, off the panel, is the camera's.
pub(crate) fn scroll_hull_panel(
    mut wheel: MessageReader<MouseWheel>,
    q_panel: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<HullScrollMarker>,
    >,
) {
    if !q_panel
        .iter()
        .any(|(_, _, hovered)| hovered.is_some_and(Hovered::get))
    {
        wheel.clear();
        return;
    }
    drive_wheel_scroll(wheel, q_panel);
}

/// The name of the Sections view's side column, the viewport the wheel
/// scrolls, for driven runs.
pub const HULL_SIDE_COLUMN: &str = "HullSideColumn";

/// The name prefix of the Sections and Catalogue options of the view switch:
/// `ShipView-Sections`, `ShipView-Catalogue`.
pub const HULL_VIEW_PREFIX: &str = "HullView-";

/// The Sections view's page: the 3D view beside the side column.
#[derive(Component)]
pub(crate) struct HullSectionsPage;

/// The Catalogue view's page: the parts table beside the part detail.
#[derive(Component)]
pub(crate) struct HullCataloguePage;

/// The view switch over the 3D view, shown only at a station that refits.
#[derive(Component)]
pub(crate) struct HullViewSwitch;

/// The overlay corners of the 3D view, [`metrics::GAP_L`] in from its edges.
#[derive(Clone, Copy)]
enum OverlayCornerType {
    TopLeft,
    BottomLeft,
    BottomRight,
}

/// An overlay over the 3D view: absolute in `corner`, above the section
/// badges, and transparent to the pointer outside its own controls.
fn overlay(corner: OverlayCornerType) -> impl Bundle {
    let inset = Val::Px(metrics::GAP_L);
    let (top, bottom, left, right) = match corner {
        OverlayCornerType::TopLeft => (inset, Val::Auto, inset, Val::Auto),
        OverlayCornerType::BottomLeft => (Val::Auto, inset, inset, Val::Auto),
        OverlayCornerType::BottomRight => (Val::Auto, inset, Val::Auto, inset),
    };
    (
        Node {
            position_type: PositionType::Absolute,
            top,
            bottom,
            left,
            right,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: Val::Px(metrics::GAP_L),
            row_gap: Val::Px(metrics::GAP_S),
            ..default()
        },
        Pickable::IGNORE,
        ZIndex(2),
    )
}

/// The Sections and Catalogue switch: the option of `view` selected. Both
/// views' heads carry one.
pub(crate) fn spawn_hull_view_switch(parent: &mut ChildSpawnerCommands, view: HullViewType) {
    parent.spawn(segmented_container()).with_children(|seg| {
        for (label, option) in [
            ("Sections", HullViewType::Sections),
            ("Catalogue", HullViewType::Catalogue),
        ] {
            let mut entity = seg.spawn((
                Name::new(format!("{HULL_VIEW_PREFIX}{label}")),
                segmented_option_fit(label),
                ButtonCueType::Owned,
            ));
            if option == view {
                entity.insert(Selected);
            }
            entity.observe(
                move |_activate: On<Activate>,
                      mut runtime: ResMut<HullRuntime>,
                      bank: Option<Res<SoundBank<UiSfx>>>,
                      mut commands: Commands| {
                    if runtime.view == option
                        || (!runtime.refits && option == HullViewType::Catalogue)
                    {
                        return;
                    }
                    runtime.view = option;
                    play_menu_select(&mut commands, bank.as_deref());
                },
            );
        }
    });
}

/// The Hull page: the Sections view and the Catalogue view, one shown at a
/// time ([`update_hull_view`]).
///
/// Sections is the 3D view beside a side column. Over the view stand the
/// view switch (top left), the section legend (bottom left), and the key
/// hints with Fit and Reset (bottom right). The column holds the Hull panel
/// (the hull summary, In progress, Missing, Distress) over the Section
/// panel (the picked section: its head, Controls, Repair, Rebuild, Remove;
/// or the Placing block while a part is in hand). The panels' systems fill
/// them (`super::panel`, `super::rebuild`, `super::repair_jobs`).
///
/// Catalogue is the parts table beside the part detail (`super::catalogue`).
pub(crate) fn hull_body(body: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    body.spawn((
        HullSectionsPage,
        Name::new("HullSectionsPage"),
        view_split(),
    ))
    .with_children(|split| {
        split
            .spawn((
                Name::new("HullViewArea"),
                Node {
                    border: UiRect::all(Val::Px(BORDER_W)),
                    ..viewport_node()
                },
                panel(),
                ThemedRadius::panel(),
            ))
            .with_children(|area| {
                // The overlays are the view's siblings, not its children: a
                // click on Fit must not bubble into the view's place click.
                area.spawn((
                    HullViewportMarker,
                    Name::new("HullViewport"),
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(0.0),
                        bottom: Val::Px(0.0),
                        left: Val::Px(0.0),
                        right: Val::Px(0.0),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    ImageNode::default(),
                ))
                .with_children(spawn_hull_rebind_prompt)
                .observe(on_hull_viewport_enter)
                .observe(on_hull_viewport_move)
                .observe(on_hull_viewport_leave)
                .observe(on_hull_viewport_click);
                area.spawn((
                    HullViewSwitch,
                    Name::new("HullViewSwitch"),
                    overlay(OverlayCornerType::TopLeft),
                ))
                .with_children(|corner| spawn_hull_view_switch(corner, HullViewType::Sections));
                area.spawn((
                    Name::new("HullLegend"),
                    overlay(OverlayCornerType::BottomLeft),
                ))
                .with_children(|legend| {
                    for icon in SectionIconType::ALL {
                        legend.spawn(legend_entry()).with_children(|entry| {
                            entry.spawn(icon_node(
                                icons.section(icon),
                                icon.color(),
                                LEGEND_ICON_PX,
                            ));
                            entry.spawn(text(icon.label(), TextRole::Body));
                        });
                    }
                });
                area.spawn((
                    Name::new("HullViewControls"),
                    overlay(OverlayCornerType::BottomRight),
                ))
                .with_children(|corner| {
                    spawn_pane_hints(corner, SHIP_KEY_HINTS, SHIP_POINTER_HINTS);
                    corner
                        .spawn((button(ButtonSpec::control("Fit")), Name::new("HullFit")))
                        .observe(on_hull_fit_button);
                    corner
                        .spawn((button(ButtonSpec::control("Reset")), Name::new("HullReset")))
                        .observe(on_hull_reset_button);
                });
            });
        // One viewport, as every page's detail panel: the Missing and In
        // progress tables, and a section's Repair, Rebuild and Remove, can
        // each run past a short window, and the column scrolls them all.
        split
            .spawn((
                HullScrollMarker,
                Name::new(HULL_SIDE_COLUMN),
                Node {
                    width: Val::Px(metrics::SIDE_PANEL_W),
                    flex_shrink: 0.0,
                    min_height: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(metrics::GAP_L),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                ScrollPosition::default(),
                Hovered::default(),
            ))
            .with_children(|column| {
                column
                    .spawn((Name::new("HullSummaryPanel"), side_panel(false)))
                    .with_children(|panel| {
                        spawn_hull_summary(panel);
                        spawn_hull_repair_jobs(panel);
                        spawn_hull_missing(panel);
                        #[cfg(not(target_arch = "wasm32"))]
                        spawn_hull_rescue(panel);
                    });
                column
                    .spawn((HullPanelMarker, Name::new("HullPanel"), side_panel(true)))
                    .with_children(|panel| {
                        spawn_hull_held_block(panel, icons);
                        panel
                            .spawn((
                                HullSelectionBlock,
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(metrics::GAP_L),
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                            ))
                            .with_children(spawn_hull_section_panel);
                    });
            });
    });
    spawn_hull_catalogue(body);
}

/// Cache whether the ship is docked at a living station that refits and
/// the view shows the player ship, not a [`HullViewSubject`]
/// (`HullRuntime::refits`). Show the page of the current view, and the
/// switch only while it refits: away from a refit the view is Sections. The
/// ship camera renders only while its view shows.
pub(crate) fn update_hull_view(
    mut runtime: ResMut<HullRuntime>,
    subject: Res<HullViewSubject>,
    site: StationSite,
    mut q_sections: Query<&mut Node, (With<HullSectionsPage>, Without<HullCataloguePage>)>,
    mut q_catalogue: Query<&mut Node, (With<HullCataloguePage>, Without<HullSectionsPage>)>,
    mut q_switch: Query<
        &mut Node,
        (
            With<HullViewSwitch>,
            Without<HullSectionsPage>,
            Without<HullCataloguePage>,
        ),
    >,
    mut q_camera: Query<&mut Camera, With<HullCameraMarker>>,
) {
    let refits = runtime.active
        && subject.0 == HullSubjectType::Player
        && site.gate(StationServiceType::Refit);
    if runtime.refits != refits {
        runtime.refits = refits;
    }
    if !runtime.active {
        return;
    }
    if !runtime.refits && runtime.view != HullViewType::Sections {
        runtime.view = HullViewType::Sections;
    }
    let shown = |on: bool| if on { Display::Flex } else { Display::None };
    let sections = runtime.view == HullViewType::Sections;
    for mut node in &mut q_sections {
        let display = shown(sections);
        if node.display != display {
            node.display = display;
        }
    }
    for mut node in &mut q_catalogue {
        let display = shown(!sections);
        if node.display != display {
            node.display = display;
        }
    }
    for mut node in &mut q_switch {
        let display = shown(runtime.refits);
        if node.display != display {
            node.display = display;
        }
    }
    for mut camera in &mut q_camera {
        if camera.is_active != sections {
            camera.is_active = sections;
        }
    }
}

/// The banner across the top of the view while a rebind is armed, hidden
/// until then: `Bind` and the section, the keys that end the capture, and
/// the tag of a refused source. [`update_hull_rebind_prompt`] fills it.
pub(crate) fn spawn_hull_rebind_prompt(view: &mut ChildSpawnerCommands) {
    view.spawn((
        HullPanelField::RebindPrompt,
        Name::new("HullRebindPrompt"),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            top: Val::Px(metrics::GAP_L),
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Pickable::IGNORE,
        // Above the section badges, its siblings.
        ZIndex(2),
    ))
    .with_children(|row| {
        row.spawn((
            Node {
                column_gap: Val::Px(metrics::GAP),
                align_items: bevy::prelude::AlignItems::Center,
                height: Val::Px(metrics::CONTROL_H),
                padding: UiRect::axes(Val::Px(metrics::GAP), Val::Px(0.0)),
                ..default()
            },
            BackgroundColor(Color::NONE),
            ThemedFill::alpha(UiColorType::Background, 0.85),
            ThemedRadius::control(),
            Pickable::IGNORE,
        ))
        .with_children(|banner| {
            banner.spawn((
                HullPanelField::RebindPrompt,
                text_toned("", TextRole::Value, UiColorType::Accent),
            ));
            for word in [REBIND_IN_USE, REBIND_RESERVED] {
                banner.spawn((HullRebindRefusal(word), tag(word, UiColorType::Danger)));
            }
            banner.spawn((HullRebindDriveKey, key_chip("Backspace")));
            banner.spawn(key_chip("Esc"));
        });
    });
}

/// The invisible cover over the whole interface while a section rebind owns the
/// mouse. Bevy picking sends a click to the panel whatever `apply_hull_rebind`
/// reads off `ButtonInput`, so without it the click that binds Left Mouse would
/// also fire the Delete button, tab or blip under the pointer on its release.
#[derive(Component, Debug)]
pub(crate) struct HullRebindClickGuard;

/// Spawn the [`HullRebindClickGuard`] under the interface root, above the card.
/// It takes no hover, so a blocked click has no target at all.
pub(crate) fn spawn_hull_rebind_click_guard(root: &mut ChildSpawnerCommands) {
    root.spawn((
        HullRebindClickGuard,
        Name::new("HullRebindClickGuard"),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(0.0),
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(0.0),
            ..default()
        },
        Visibility::Hidden,
        Pickable {
            should_block_lower: true,
            is_hoverable: false,
        },
        ZIndex(1),
    ));
}

/// Show the [`HullRebindClickGuard`] for as long as [`HullRuntime::rebind_armed`]
/// holds. That covers the release of the captured click: `rebind_swallow` holds
/// until every button is up, and picking reads that release first.
///
/// A press already down when a key arms the capture needs more than the guard.
/// Bevy aims a click at the previous frame's hover, so the release one frame
/// later still reaches that button, and a later release reaches nothing and
/// leaves the button pressed. Taking [`Pressed`] off answers both: a click on a
/// button without it does not activate.
pub(crate) fn sync_hull_rebind_click_guard(
    runtime: Res<HullRuntime>,
    mut commands: Commands,
    mut q_guard: Query<&mut Visibility, With<HullRebindClickGuard>>,
    q_pressed: Query<Entity, (With<Button>, With<Pressed>)>,
) {
    let armed = runtime.rebind_armed();
    let shown = if armed {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut q_guard {
        visibility.set_if_neq(shown);
    }
    if armed {
        for button in &q_pressed {
            commands.entity(button).remove::<Pressed>();
        }
    }
}

/// Apply in-app [`SectionRepairCommand`] messages (the `P` action key and the
/// panel button) to player-ship sections: start a plate repair job by
/// [`start_plate_repair`], or buzz a refusal: the disabled Repair and its
/// Danger "/ max" already show why. A target that is not a live section of
/// the player ship is skipped: every writer takes it from the pane's own
/// list.
#[expect(
    clippy::type_complexity,
    reason = "the player ship's hold and jobs beside the section reads"
)]
pub(crate) fn apply_hull_section_commands(
    mut messages: MessageReader<SectionRepairCommand>,
    mut q_player: Query<
        (Entity, Option<&ShipInventory>, Option<&mut ShipRepairJobs>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_view: Query<
        (
            &ChildOf,
            &SectionCode,
            Option<&Health>,
            Has<IntegrityDisabledMarker>,
        ),
        With<SectionMarker>,
    >,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok((player, inventory, jobs)) = q_player.single_mut() else {
        messages.clear();
        return;
    };
    let inventory = inventory.expect("the player ship carries a ShipInventory");
    // The jobs this frame starts, on top of the ones already running, so two
    // commands in one frame see each other.
    let mut running = jobs.as_deref().cloned().unwrap_or_default();
    let mut started = Vec::new();
    for command in messages.read() {
        let Ok((child, code, health, disabled)) = q_view.get(command.target) else {
            continue;
        };
        if child.0 != player {
            continue;
        }
        let free_plates = running
            .free_hold(inventory)
            .count(&ItemDesignId::from(ItemRoleType::HullPlate));
        match start_plate_repair(
            &code.0,
            command.target,
            health,
            disabled,
            running
                .get(&RepairJobKey::Section(command.target))
                .is_some(),
            command.requested_plates,
            free_plates,
        ) {
            // The new job row in the Repairs block shows a start.
            Some(job) => {
                running.push(job.clone());
                started.push(job);
                play_menu_select(&mut commands, bank.as_deref());
            }
            None => play_menu_deny(&mut commands, bank.as_deref()),
        }
    }
    if started.is_empty() {
        return;
    }
    match jobs {
        Some(mut jobs) => jobs.0.extend(started),
        None => {
            commands.entity(player).insert(ShipRepairJobs(started));
        }
    }
}
