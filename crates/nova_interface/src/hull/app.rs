//! The Hull page's layout: the Sections view (the 3D view, its overlays and
//! the side column) and the Catalogue view's page, and the view switch.
//!
//! Touch this module when changing where the Hull page's parts stand.

use bevy::{
    input::mouse::MouseWheel,
    picking::hover::Hovered,
    prelude::*,
    ui::Pressed,
    ui_widgets::{Activate, Button},
};
use nova_gameplay::prelude::*;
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
    queue::{HullQueueHead, HullQueuePanel, HullQueueRows, HULL_QUEUE_PANEL},
    rebuild::{StationSite, StationSiteType},
    scene::*,
    sections::*,
};
use crate::{
    craft::{over_job_panel, side_column, side_panel, spawn_job_panel},
    icons::{icon_node, InterfaceIcons, SectionIconType},
    pane::{
        legend_entry, spawn_pane_hints, view_split, viewport_node, LEGEND_ICON_PX, SHIP_KEY_HINTS,
        SHIP_POINTER_HINTS,
    },
};

/// Marks a Hull page node the wheel scrolls while the pointer is over it:
/// the Sections view's detail and In progress rows, the parts table and the
/// part detail.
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

/// The name of the Sections view's detail, the side column's viewport over
/// the In progress panel that the wheel scrolls, for driven runs.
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

/// An overlay row over the 3D view, [`metrics::GAP_L`] in from its edges:
/// along the `top` or the foot, above the section badges, and transparent to
/// the pointer outside its own controls. A narrow view breaks it in lines.
fn overlay(top: bool) -> impl Bundle {
    let inset = Val::Px(metrics::GAP_L);
    let (top, bottom) = if top {
        (inset, Val::Auto)
    } else {
        (Val::Auto, inset)
    };
    (
        Node {
            position_type: PositionType::Absolute,
            top,
            bottom,
            left: inset,
            right: inset,
            ..overlay_row()
        },
        Pickable::IGNORE,
        ZIndex(2),
    )
}

/// The flow of an overlay row's parts.
fn overlay_row() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        column_gap: Val::Px(metrics::GAP_L),
        row_gap: Val::Px(metrics::GAP_S),
        ..default()
    }
}

/// The view switch's options, left to right, by label.
pub(super) const VIEW_OPTIONS: [(&str, HullViewType); 2] = [
    ("Sections", HullViewType::Sections),
    ("Catalogue", HullViewType::Catalogue),
];

/// The name of the view switch's option `label`.
pub(super) fn view_option_name(label: &str) -> String {
    format!("{HULL_VIEW_PREFIX}{label}")
}

/// The Sections and Catalogue switch: the option of `view` selected. Both
/// views' heads carry one.
pub(crate) fn spawn_hull_view_switch(parent: &mut ChildSpawnerCommands, view: HullViewType) {
    parent.spawn(segmented_container()).with_children(|seg| {
        for (label, option) in VIEW_OPTIONS {
            let mut entity = seg.spawn((
                Name::new(view_option_name(label)),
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
/// view switch (top left), the key hints with Fit and Reset (top right), and
/// the section legend (bottom left). The column's detail holds the
/// Hull panel (the hull summary, Distress) over the Section panel (the
/// picked section: its head, Controls, Repair, Rebuild, Remove; or the
/// Placing block while a part is in hand); In progress stands at its foot.
/// The panels' systems fill them (`super::panel`, `super::rebuild`,
/// `super::queue`).
///
/// Catalogue is the parts table beside the part detail (`super::catalogue`).
pub(crate) fn hull_body(body: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    body.spawn((
        HullSectionsPage,
        Name::new("HullSectionsPage"),
        view_split(),
        NarrowFitType::Stack {
            gap: metrics::GAP_L,
        },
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
                // The keys stand at the top: the message box covers the foot
                // while a line is up, and a line may name one of them.
                area.spawn((Name::new("HullViewBar"), overlay(true)))
                    .with_children(|bar| {
                        bar.spawn((
                            HullViewSwitch,
                            Name::new("HullViewSwitch"),
                            Node::default(),
                            Pickable::IGNORE,
                        ))
                        .with_children(|slot| spawn_hull_view_switch(slot, HullViewType::Sections));
                        bar.spawn((
                            Name::new("HullViewControls"),
                            Node {
                                // To the right edge, on a line of its own too.
                                margin: UiRect::left(Val::Auto),
                                ..overlay_row()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|controls| {
                            controls
                                .spawn((overlay_row(), NarrowFitType::Hidden, Pickable::IGNORE))
                                .with_children(|hints| {
                                    spawn_pane_hints(hints, SHIP_KEY_HINTS, &[], SHIP_POINTER_HINTS)
                                });
                            controls
                                .spawn((button(ButtonSpec::control("Fit")), Name::new("HullFit")))
                                .observe(on_hull_fit_button);
                            controls
                                .spawn((
                                    button(ButtonSpec::control("Reset")),
                                    Name::new("HullReset"),
                                ))
                                .observe(on_hull_reset_button);
                        });
                    });
                // Over half a narrow page the legend and the hints cover the ship.
                area.spawn((
                    Name::new("HullLegend"),
                    overlay(false),
                    NarrowFitType::Hidden,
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
            });
        // The detail, the Hull and Section panels, scrolls in one viewport
        // over the In progress panel at the column's foot, as the Inventory
        // pane's and the Catalogue's: a section's Repair, Rebuild and Remove
        // can run past a short window, and so can the queue.
        split
            .spawn((
                side_column(),
                NarrowFitType::Below {
                    width: metrics::SIDE_PANEL_W,
                    height: 50.0,
                },
            ))
            .with_children(|column| {
                column
                    .spawn((
                        HullScrollMarker,
                        Name::new(HULL_SIDE_COLUMN),
                        Node {
                            flex_grow: 1.0,
                            // A zero basis keeps a tall detail from squeezing the
                            // queue: the detail takes what the queue leaves, at
                            // least half, and scrolls the rest.
                            flex_basis: px(0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(metrics::GAP_L),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        ScrollPosition::default(),
                        Hovered::default(),
                    ))
                    .entry::<Node>()
                    .and_modify(over_job_panel)
                    .entity()
                    .with_edge_scroll_bar()
                    .with_children(|detail| {
                        detail
                            .spawn((Name::new("HullSummaryPanel"), side_panel(false)))
                            .with_children(|panel| {
                                spawn_hull_summary(panel);
                                #[cfg(not(target_arch = "wasm32"))]
                                spawn_hull_rescue(panel);
                            });
                        detail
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
                spawn_job_panel(
                    column,
                    (HullQueuePanel, Name::new(HULL_QUEUE_PANEL)),
                    HullQueueHead,
                    (HullQueueRows::default(), HullScrollMarker),
                );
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
    let refits =
        runtime.active && subject.0 == HullSubjectType::Player && site.gate(StationSiteType::Refit);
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
