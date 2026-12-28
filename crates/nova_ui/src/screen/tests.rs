//! The scroll unit contract and the every-frame clamp.

use bevy::{
    ecs::system::RunSystemOnce,
    input::{
        mouse::{MouseScrollUnit, MouseWheel},
        touch::TouchPhase,
    },
    prelude::*,
};

use super::*;

/// A viewport 300 physical px tall holding 500 physical px of content, at
/// `scale` device pixels per logical pixel.
fn viewport(scale: f32) -> ComputedNode {
    ComputedNode {
        size: Vec2::new(200.0, 300.0),
        content_size: Vec2::new(200.0, 500.0),
        inverse_scale_factor: 1.0 / scale,
        ..ComputedNode::DEFAULT
    }
}

#[test]
fn max_scroll_y_is_logical_pixels_at_every_scale() {
    // 500 - 300 = 200 PHYSICAL px of overflow. `ScrollPosition` is logical, so
    // the answer must shrink with the scale factor, not stay at 200.
    assert_eq!(max_scroll_y(Some(&viewport(1.0))), 200.0);
    assert_eq!(
        max_scroll_y(Some(&viewport(2.0))),
        100.0,
        "on a 2x display the maximum is half the physical overflow"
    );
    assert_eq!(
        max_scroll_y(None),
        f32::MAX,
        "before layout there is nothing measured to clamp against"
    );
}

#[test]
fn page_step_is_logical_pixels_at_every_scale() {
    assert_eq!(page_step(Some(&viewport(1.0))), 240.0);
    assert_eq!(
        page_step(Some(&viewport(2.0))),
        120.0,
        "one page is 0.8 of the LOGICAL viewport, not 1.6 of it"
    );
    assert_eq!(page_step(None), 0.0);
}

/// The wheel delta is logical too, so the same gesture must land at the same
/// clamped offset whatever the display scale.
#[test]
fn wheel_clamps_at_both_ends() {
    let scroll_after = |scale: f32, start_y: f32, wheel_y: f32| -> f32 {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.world_mut().init_resource::<Messages<MouseWheel>>();
        app.world_mut().spawn((
            ScrollViewport,
            viewport(scale),
            ScrollPosition(Vec2::new(0.0, start_y)),
        ));
        app.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Pixel,
            x: 0.0,
            y: wheel_y,
            window: Entity::PLACEHOLDER,
            phase: TouchPhase::Moved,
        });
        app.world_mut()
            .run_system_once(scroll_viewports)
            .expect("scroll driver runs");
        app.world_mut()
            .query::<&ScrollPosition>()
            .single(app.world())
            .expect("one scroll position")
            .0
            .y
    };

    assert_eq!(
        scroll_after(1.0, 0.0, 5.0),
        0.0,
        "wheel up clamps at the top"
    );
    assert_eq!(scroll_after(1.0, 0.0, -50.0), 50.0);
    assert_eq!(
        scroll_after(2.0, 0.0, -500.0),
        100.0,
        "the bottom clamp is the logical maximum, not the physical one"
    );
}

/// F28: nothing re-clamped when the CONTENT shrank, so collapsing a section left
/// the pane scrolled past its end and rendering blank.
#[test]
fn clamp_pulls_a_stale_offset_back_when_content_shrinks() {
    let mut app = App::new();
    let panel = app
        .world_mut()
        .spawn((
            ScrollViewport,
            viewport(1.0),
            ScrollPosition(Vec2::new(0.0, 200.0)),
        ))
        .id();

    // The content collapses to less than the viewport: no overflow left at all.
    app.world_mut().entity_mut(panel).insert(ComputedNode {
        content_size: Vec2::new(200.0, 100.0),
        ..viewport(1.0)
    });
    app.world_mut()
        .run_system_once(clamp_viewports)
        .expect("clamp runs");

    assert_eq!(
        app.world()
            .entity(panel)
            .get::<ScrollPosition>()
            .unwrap()
            .0
            .y,
        0.0,
        "a shrinking content size pulls the stored offset back to the top"
    );
}

#[test]
fn hovered_viewport_takes_the_whole_wheel() {
    use bevy::picking::hover::Hovered;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.world_mut().init_resource::<Messages<MouseWheel>>();
    let hovered = app
        .world_mut()
        .spawn((
            ScrollViewport,
            viewport(1.0),
            ScrollPosition::default(),
            Hovered(true),
        ))
        .id();
    let idle = app
        .world_mut()
        .spawn((
            ScrollViewport,
            viewport(1.0),
            ScrollPosition::default(),
            Hovered(false),
        ))
        .id();
    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Pixel,
        x: 0.0,
        y: -30.0,
        window: Entity::PLACEHOLDER,
        phase: TouchPhase::Moved,
    });
    app.world_mut()
        .run_system_once(scroll_viewports)
        .expect("scroll driver runs");

    assert_eq!(
        app.world()
            .entity(hovered)
            .get::<ScrollPosition>()
            .unwrap()
            .0
            .y,
        30.0
    );
    assert_eq!(
        app.world()
            .entity(idle)
            .get::<ScrollPosition>()
            .unwrap()
            .0
            .y,
        0.0,
        "the unhovered viewport stays put while a sibling is hovered"
    );
}

/// The wheel rule is a property of the BUNDLE, not of the driver.
///
/// `hovered_viewport_takes_the_whole_wheel` above hand-spawns `Hovered`, so it
/// stayed green the whole time production attached none and one notch moved
/// every pane at once - the bug that shipped in v0.12.0. This spawns what
/// production spawns and reaches for the component through the world, the way
/// the picking backend does, so a bundle that drops it fails here instead of
/// passing quietly.
#[test]
fn a_spawned_viewport_carries_the_hover_the_wheel_rule_reads() {
    use bevy::picking::hover::Hovered;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.world_mut().init_resource::<Messages<MouseWheel>>();
    let under = app
        .world_mut()
        .spawn((scroll_viewport(), viewport(1.0)))
        .id();
    let beside = app
        .world_mut()
        .spawn((scroll_viewport(), viewport(1.0)))
        .id();

    // THE assertion. `Hovered` is what the picking backend writes into when the
    // pointer enters a pane, and it can only write one the bundle already put
    // there; without it `any_hovered` is false forever.
    assert!(
        app.world().get::<Hovered>(under).is_some(),
        "scroll_viewport() has to carry Hovered, or no pane ever reports hover"
    );
    assert!(
        app.world().get::<Hovered>(beside).is_some(),
        "and every pane carries one, so the driver can tell them apart"
    );

    // The rest is what that component BUYS, standing in for the backend. It is
    // confirmation, not the gate: this insert would put the component back.
    app.world_mut().entity_mut(under).insert(Hovered(true));

    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Pixel,
        x: 0.0,
        y: -30.0,
        window: Entity::PLACEHOLDER,
        phase: TouchPhase::Moved,
    });
    app.world_mut()
        .run_system_once(scroll_viewports)
        .expect("scroll driver runs");

    assert_eq!(
        app.world()
            .entity(under)
            .get::<ScrollPosition>()
            .unwrap()
            .0
            .y,
        30.0,
        "the pane under the pointer takes the notch"
    );
    assert_eq!(
        app.world()
            .entity(beside)
            .get::<ScrollPosition>()
            .unwrap()
            .0
            .y,
        0.0,
        "and the pane beside it stays put, which is the whole rule"
    );
}

/// The bar is spawned beside the pane it drives, in one `children!` that
/// cannot name either entity. The wiring pass is what makes that legal.
#[test]
fn a_scroll_bar_takes_the_pane_beside_it() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let row = app
        .world_mut()
        .spawn(scroll_row())
        .with_children(|row| {
            row.spawn((scroll_column(), scroll_viewport()));
            row.spawn(scroll_bar());
        })
        .id();
    app.world_mut().run_system_once(wire_scroll_bars).unwrap();

    let children: Vec<Entity> = app.world().entity(row).get::<Children>().unwrap().to_vec();
    let (pane, bar) = (children[0], children[1]);
    assert_eq!(
        app.world()
            .entity(bar)
            .get::<bevy::ui_widgets::Scrollbar>()
            .map(|bar| bar.target),
        Some(pane),
        "the bar drives the viewport it stands next to"
    );
}

/// A bar left pointing at a despawned pane drives nothing, so the pass has to
/// look again rather than trusting the component it already wrote.
#[test]
fn a_rebuilt_pane_is_picked_up_again() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let row = app
        .world_mut()
        .spawn(scroll_row())
        .with_children(|row| {
            row.spawn((scroll_column(), scroll_viewport()));
            row.spawn(scroll_bar());
        })
        .id();
    app.world_mut().run_system_once(wire_scroll_bars).unwrap();

    let children: Vec<Entity> = app.world().entity(row).get::<Children>().unwrap().to_vec();
    app.world_mut().entity_mut(children[0]).despawn();
    let fresh = app
        .world_mut()
        .spawn((scroll_column(), scroll_viewport(), ChildOf(row)))
        .id();
    app.world_mut().run_system_once(wire_scroll_bars).unwrap();

    assert_eq!(
        app.world()
            .entity(children[1])
            .get::<bevy::ui_widgets::Scrollbar>()
            .map(|bar| bar.target),
        Some(fresh),
        "the bar follows the pane that replaced the one it had"
    );
}

/// A page can open and close within two frames: the despawn is then queued
/// before the wiring, and the wiring still sees the bar.
#[test]
fn a_bar_whose_page_closes_in_the_same_frame_is_let_go() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let row = app
        .world_mut()
        .spawn(scroll_row())
        .with_children(|row| {
            row.spawn((scroll_column(), scroll_viewport()));
            row.spawn(scroll_bar());
        })
        .id();
    let close = move |mut commands: Commands| commands.entity(row).despawn();
    app.add_systems(Update, (close, wire_scroll_bars).chain_ignore_deferred());

    app.update();

    assert!(app.world().get_entity(row).is_err(), "the page is gone");
}

/// A bar over a pane with nothing to scroll is a bright line saying nothing.
/// It keeps its slot in the row - the pane must not change width when the bar
/// comes and goes - and stops being painted.
#[test]
fn a_bar_is_painted_only_while_its_pane_can_move() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let short = app
        .world_mut()
        .spawn((
            scroll_column(),
            scroll_viewport(),
            ComputedNode {
                size: Vec2::new(200.0, 300.0),
                content_size: Vec2::new(200.0, 120.0),
                inverse_scale_factor: 1.0,
                ..ComputedNode::DEFAULT
            },
        ))
        .id();
    let bar = app
        .world_mut()
        .spawn((
            scroll_bar(),
            bevy::ui_widgets::Scrollbar::new(
                short,
                bevy::ui_widgets::ControlOrientation::Vertical,
                24.0,
            ),
        ))
        .id();
    app.world_mut()
        .run_system_once(hide_idle_scroll_bars)
        .unwrap();
    assert_eq!(
        app.world().entity(bar).get::<Visibility>(),
        Some(&Visibility::Hidden),
        "nothing overflows, so nothing is painted"
    );

    app.world_mut().entity_mut(short).insert(ComputedNode {
        size: Vec2::new(200.0, 300.0),
        content_size: Vec2::new(200.0, 900.0),
        inverse_scale_factor: 1.0,
        ..ComputedNode::DEFAULT
    });
    app.world_mut()
        .run_system_once(hide_idle_scroll_bars)
        .unwrap();
    assert_eq!(
        app.world().entity(bar).get::<Visibility>(),
        Some(&Visibility::Inherited),
        "the content outgrew the pane, so the bar says how far"
    );
}

/// A bar outlives the pane it drives for as long as the frame that despawns
/// one takes to despawn the other. Unknown is not "scrolls forever": an
/// unmeasured or missing pane leaves a full-track bar standing over nothing.
#[test]
fn a_bar_over_a_pane_that_is_gone_is_not_painted() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let pane = app
        .world_mut()
        .spawn((
            scroll_column(),
            scroll_viewport(),
            ComputedNode {
                size: Vec2::new(200.0, 300.0),
                content_size: Vec2::new(200.0, 900.0),
                inverse_scale_factor: 1.0,
                ..ComputedNode::DEFAULT
            },
        ))
        .id();
    let bar = app
        .world_mut()
        .spawn((
            scroll_bar(),
            bevy::ui_widgets::Scrollbar::new(
                pane,
                bevy::ui_widgets::ControlOrientation::Vertical,
                24.0,
            ),
        ))
        .id();
    app.world_mut()
        .run_system_once(hide_idle_scroll_bars)
        .unwrap();
    assert_eq!(
        app.world().entity(bar).get::<Visibility>(),
        Some(&Visibility::Inherited),
        "the pane overflows while it is there"
    );

    app.world_mut().entity_mut(pane).despawn();
    app.world_mut()
        .run_system_once(hide_idle_scroll_bars)
        .unwrap();

    assert_eq!(
        app.world().entity(bar).get::<Visibility>(),
        Some(&Visibility::Hidden),
        "and the bar goes with it"
    );
}

mod float {
    use bevy::prelude::*;

    use crate::screen::{bottom_edge_px, clear_of, hang_at, Hang};

    /// A node measured at some scale factor, sized in PHYSICAL pixels the way
    /// layout reports it.
    fn measured(logical: Vec2, scale: f32) -> ComputedNode {
        ComputedNode {
            size: logical * scale,
            inverse_scale_factor: 1.0 / scale,
            ..default()
        }
    }

    /// Centred on the anchor and `gap` above it - the hang the editor's plates
    /// and chips use. A test fixture rather than a constructor on [`Hang`]:
    /// every real caller states its own alignment, and the sweeps below need
    /// both directions from one line.
    fn above(gap: f32) -> Hang {
        Hang {
            align: Vec2::new(0.5, 1.0),
            gap: Vec2::new(0.0, -gap),
        }
    }

    /// Centred on the anchor and `gap` below it.
    fn below(gap: f32) -> Hang {
        Hang {
            align: Vec2::new(0.5, 0.0),
            gap: Vec2::new(0.0, gap),
        }
    }

    /// The defect the helper exists for: a label is offset by its own LOGICAL
    /// size, whatever the screen measures it in.
    #[test]
    fn a_label_hangs_by_its_logical_size_at_any_scale_factor() {
        let anchor = Vec2::new(400.0, 300.0);
        let viewport = Vec2::new(1024.0, 768.0);
        let at_1x = hang_at(
            anchor,
            above(4.0),
            &measured(Vec2::new(80.0, 20.0), 1.0),
            viewport,
        );
        let at_2x = hang_at(
            anchor,
            above(4.0),
            &measured(Vec2::new(80.0, 20.0), 2.0),
            viewport,
        );

        assert_eq!(at_1x, Some(Vec2::new(360.0, 276.0)));
        assert_eq!(
            at_2x, at_1x,
            "the same label on a HiDPI screen went half its physical size out of place"
        );
    }

    /// Below is the same alignment the other way up.
    #[test]
    fn below_hangs_under_the_anchor() {
        let at = hang_at(
            Vec2::new(400.0, 300.0),
            below(6.0),
            &measured(Vec2::new(80.0, 20.0), 1.0),
            Vec2::new(1024.0, 768.0),
        );

        assert_eq!(at, Some(Vec2::new(360.0, 306.0)));
    }

    /// A label anchored at the edge slides along it instead of hanging off it.
    #[test]
    fn a_label_at_the_edge_stays_on_screen() {
        let viewport = Vec2::new(1024.0, 768.0);
        let node = measured(Vec2::new(200.0, 40.0), 1.0);

        let right = hang_at(Vec2::new(1020.0, 400.0), below(0.0), &node, viewport)
            .expect("an anchor on the edge is still on screen");
        assert_eq!(
            right.x, 824.0,
            "pulled in by the width that would have hung over"
        );

        let top = hang_at(Vec2::new(400.0, 10.0), above(0.0), &node, viewport)
            .expect("an anchor near the top is still on screen");
        assert_eq!(top.y, 0.0, "and pushed down off the top edge");
    }

    /// A node wider than the screen shows its START rather than its middle,
    /// and never lands at a negative offset.
    #[test]
    fn a_label_too_big_for_the_screen_pins_to_the_corner() {
        let at = hang_at(
            Vec2::new(100.0, 100.0),
            above(0.0),
            &measured(Vec2::new(900.0, 300.0), 1.0),
            Vec2::new(320.0, 200.0),
        );

        assert_eq!(at, Some(Vec2::ZERO));
    }

    /// `Camera::world_to_viewport` has no x/y range check, so a node in front
    /// of the camera but BESIDE the frame answers `Ok` with a point that is not
    /// on screen. Clamping it pins a label to the border for something nobody
    /// can see.
    #[test]
    fn an_anchor_off_the_screen_has_nowhere_to_hang() {
        let viewport = Vec2::new(1024.0, 768.0);
        let node = measured(Vec2::new(80.0, 20.0), 1.0);

        for anchor in [
            Vec2::new(-40.0, 300.0),
            Vec2::new(1100.0, 300.0),
            Vec2::new(400.0, -5.0),
            Vec2::new(400.0, 900.0),
        ] {
            assert_eq!(
                hang_at(anchor, above(4.0), &node, viewport),
                None,
                "{anchor:?} is outside {viewport:?}"
            );
        }
    }

    /// The pile the de-collision exists for: three anchors on the same few
    /// pixels come back on three rows.
    #[test]
    fn a_second_label_on_the_same_point_is_lifted_clear() {
        let viewport = Vec2::new(1024.0, 768.0);
        let clearance = Vec2::new(52.0, 22.0);
        let mut standing = Vec::new();

        let spots: Vec<Vec2> = (0..3)
            .map(|_| clear_of(Vec2::new(400.0, 300.0), clearance, viewport, &mut standing))
            .collect();

        assert_eq!(spots[0], Vec2::new(400.0, 300.0), "the first gets its spot");
        assert_eq!(
            spots[1],
            Vec2::new(400.0, 278.0),
            "the second lifts one row"
        );
        assert_eq!(
            spots[2],
            Vec2::new(400.0, 256.0),
            "and the third clears both"
        );
    }

    /// A far-apart anchor is left alone: the lift is for a pile, not a tax on
    /// every label.
    #[test]
    fn a_label_with_room_stands_where_it_was_asked_to() {
        let mut standing = vec![Vec2::new(400.0, 300.0)];
        let spot = clear_of(
            Vec2::new(700.0, 300.0),
            Vec2::new(52.0, 22.0),
            Vec2::new(1024.0, 768.0),
            &mut standing,
        );

        assert_eq!(spot, Vec2::new(700.0, 300.0));
    }

    /// The other half of the same problem: lifting past the top edge put every
    /// chip in the pile on `y = 0`, which is the one outcome the de-collision
    /// exists to prevent.
    /// With no room above, the column turns around and falls instead.
    #[test]
    fn a_pile_against_the_top_edge_falls_instead_of_stacking_off_screen() {
        let viewport = Vec2::new(1024.0, 768.0);
        let clearance = Vec2::new(52.0, 22.0);
        let mut standing = Vec::new();

        let spots: Vec<Vec2> = (0..4)
            .map(|_| clear_of(Vec2::new(400.0, 20.0), clearance, viewport, &mut standing))
            .collect();

        assert_eq!(spots[0], Vec2::new(400.0, 20.0));
        assert_eq!(spots[1], Vec2::new(400.0, 42.0), "no room up, so it falls");
        assert_eq!(spots[2], Vec2::new(400.0, 64.0));
        assert_eq!(spots[3], Vec2::new(400.0, 86.0));
    }

    /// The same defect on the other side: a widget that hangs off the widget
    /// above it. Layout reports the strip's height in physical pixels, and a
    /// stack placed at that number lands its own height too low on a 2x
    /// screen, over the thing it was measuring to clear.
    #[test]
    fn a_widget_reaches_its_logical_height_below_its_own_top() {
        let strip = Node {
            top: Val::Px(16.0),
            ..default()
        };

        assert_eq!(
            bottom_edge_px(&strip, &measured(Vec2::new(160.0, 49.0), 1.0)),
            65.0
        );
        assert_eq!(
            bottom_edge_px(&strip, &measured(Vec2::new(160.0, 49.0), 2.0)),
            65.0,
            "the same strip on a 2x screen ends at the same logical y"
        );
    }

    /// A widget a flex parent placed has no absolute top to report, and a
    /// caller stacking under it is measuring the wrong thing: it reads as its
    /// height alone rather than as an invented offset.
    #[test]
    fn a_widget_without_an_absolute_top_reports_its_height() {
        let flowed = Node {
            top: Val::Auto,
            ..default()
        };

        assert_eq!(
            bottom_edge_px(&flowed, &measured(Vec2::new(160.0, 49.0), 2.0)),
            49.0
        );
    }
}

/// A 1920x1080 window with a root built on [`window_root`] that holds a 3000
/// px list in a scroll pane. Under bevy_ui 0.20 a root with only
/// `percent(100)` sizes grew to 3036 px here and pushed the editor's canvas
/// below the window.
#[test]
fn a_window_root_stays_the_window_size_over_a_list_taller_than_the_window() {
    use bevy::{
        asset::AssetPlugin,
        camera::{ComputedCameraValues, RenderTargetInfo},
        image::TextureAtlasLayout,
        text::TextPlugin,
        ui::UiPlugin,
    };

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        TransformPlugin,
        bevy::a11y::AccessibilityPlugin,
        bevy::input::InputPlugin,
        bevy::picking::PickingPlugin,
        bevy::picking::InteractionPlugin,
        TextPlugin,
        UiPlugin,
    ));
    app.init_asset::<Image>().init_asset::<TextureAtlasLayout>();
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues {
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(1920, 1080),
                    scale_factor: 1.0,
                }),
                ..default()
            },
            ..default()
        },
    ));
    let list = app
        .world_mut()
        .spawn(Node {
            height: px(3000),
            flex_shrink: 0.0,
            ..default()
        })
        .id();
    let pane = app.world_mut().spawn(scroll_column()).add_child(list).id();
    let row = app.world_mut().spawn(scroll_row()).add_child(pane).id();
    let bar = app
        .world_mut()
        .spawn(Node {
            height: px(36),
            flex_shrink: 0.0,
            ..default()
        })
        .id();
    let root = app
        .world_mut()
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            ..window_root()
        })
        .add_children(&[bar, row])
        .id();

    for _ in 0..4 {
        app.update();
    }

    let size = |entity: Entity| app.world().get::<ComputedNode>(entity).unwrap().size();
    assert_eq!(size(root), Vec2::new(1920.0, 1080.0));
    assert_eq!(
        size(pane).y,
        1080.0 - 36.0,
        "the list scrolls inside the window"
    );
}

/// A plain button lights its ring outside its box. The first row of a list
/// stands on the top edge of the viewport, and the last one on its bottom
/// edge once the list is scrolled to its end: the viewport's clip cut that
/// side of the ring. Both scroll lists of the kit are held to it: the scroll
/// column, and a list pane whose rows scroll in the pane itself.
#[test]
fn a_scroll_list_keeps_the_whole_ring_of_its_first_and_last_row() {
    the_ring_of_an_edge_row_is_whole("scroll column", scroll_column());
    the_ring_of_an_edge_row_is_whole(
        "scrolling list pane",
        Node {
            overflow: Overflow::scroll_y(),
            ..list_pane()
        },
    );
}

/// Three pressed 40 px rows in `viewport`, 100 px high over the rows and the
/// two row gaps between them: the ring of the first row, and of the last one
/// at the end of the scroll, lies inside the clip.
fn the_ring_of_an_edge_row_is_whole(list: &str, viewport: Node) {
    use bevy::{
        asset::AssetPlugin,
        camera::{ComputedCameraValues, RenderTargetInfo},
        image::TextureAtlasLayout,
        text::TextPlugin,
        ui::{Pressed, UiGlobalTransform, UiPlugin},
    };

    use crate::theme::{base::base_ui_themes, GameUiThemes, SelectedUiTheme, PHOSPHOR_THEME_ID};

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        TransformPlugin,
        bevy::a11y::AccessibilityPlugin,
        bevy::input::InputPlugin,
        bevy::picking::PickingPlugin,
        bevy::picking::InteractionPlugin,
        TextPlugin,
        UiPlugin,
        crate::NovaUiPlugin,
    ));
    app.init_asset::<Image>().init_asset::<TextureAtlasLayout>();
    app.insert_resource(GameUiThemes(base_ui_themes()));
    app.insert_resource(SelectedUiTheme(PHOSPHOR_THEME_ID.to_string()));
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues {
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(800, 600),
                    scale_factor: 1.0,
                }),
                ..default()
            },
            ..default()
        },
    ));
    let row = |app: &mut App| {
        app.world_mut()
            .spawn((
                bevy::ui_widgets::Button,
                bevy::picking::hover::Hovered::default(),
                Node {
                    height: px(40),
                    flex_shrink: 0.0,
                    ..default()
                },
            ))
            .id()
    };
    let rows = [row(&mut app), row(&mut app), row(&mut app)];
    // 100 px of viewport over 120 px of rows and their two gaps.
    let pane = app
        .world_mut()
        .spawn((
            Node {
                max_height: px(100),
                ..viewport
            },
            scroll_viewport(),
        ))
        .add_children(&rows)
        .id();
    app.world_mut()
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            ..window_root()
        })
        .add_child(pane);

    // The vertical span of `entity`'s box, grown by `grow` of its node.
    let span = |app: &App, entity: Entity, grow: fn(&Node, &ComputedNode) -> Rect| {
        let world = app.world();
        let centre = world.get::<UiGlobalTransform>(entity).unwrap().translation;
        let local = grow(
            world.get::<Node>(entity).unwrap(),
            world.get::<ComputedNode>(entity).unwrap(),
        );
        (centre.y + local.min.y, centre.y + local.max.y)
    };
    let ring = |app: &App, entity: Entity| {
        span(app, entity, |_, computed| {
            Rect::from_center_size(Vec2::ZERO, computed.outlined_node_size())
        })
    };
    let clip = |app: &App| {
        span(app, pane, |node, computed| {
            computed.resolve_clip_rect(node.overflow, node.overflow_clip_margin)
        })
    };

    // Pressed lights the widest ring.
    app.world_mut().entity_mut(rows[0]).insert(Pressed);
    app.world_mut().entity_mut(rows[2]).insert(Pressed);
    for _ in 0..4 {
        app.update();
    }
    let (top, _) = ring(&app, rows[0]);
    assert!(
        top < span(&app, rows[0], |_, computed| computed.border_box()).0,
        "{list}: the pressed row lights a ring outside its box"
    );
    assert!(
        clip(&app).0 <= top,
        "{list}: the clip {:?} cuts the first row's ring, which starts at {top}",
        clip(&app)
    );

    let end_of_scroll = 3.0 * 40.0 + 2.0 * crate::widget::metrics::GAP_S - 100.0;
    app.world_mut()
        .entity_mut(pane)
        .insert(ScrollPosition(Vec2::new(0.0, end_of_scroll)));
    for _ in 0..4 {
        app.update();
    }
    let (_, bottom) = ring(&app, rows[2]);
    assert!(
        bottom <= clip(&app).1,
        "{list}: the clip {:?} cuts the last row's ring, which ends at {bottom}",
        clip(&app)
    );
}

/// A pane redraws its detail while the player drags the bar: the content
/// goes, the bar and its drag stay.
#[test]
fn a_redrawn_panel_keeps_its_edge_scroll_bar() {
    let mut world = World::new();
    let panel = world.spawn(Node::default()).id();
    world
        .commands()
        .entity(panel)
        .with_edge_scroll_bar()
        .with_child(Node::default());
    world.flush();
    let bar = world
        .query_filtered::<Entity, With<EdgeScrollBar>>()
        .single(&world)
        .unwrap();

    world.commands().entity(panel).despawn_scrolled();
    world.flush();

    assert_eq!(world.get::<Children>(panel).unwrap().to_vec(), [bar]);
    assert_eq!(
        world
            .get::<bevy::ui_widgets::Scrollbar>(bar)
            .unwrap()
            .target,
        panel
    );
}
