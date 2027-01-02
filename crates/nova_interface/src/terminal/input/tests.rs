use bevy::{
    input::{
        mouse::{MouseScrollUnit, MouseWheel},
        touch::TouchPhase,
        InputPlugin,
    },
    picking::{
        backend::HitData,
        hover::{update_is_hovered, HoverMap, Hovered},
        pointer::PointerId,
    },
    prelude::*,
    state::app::StatesPlugin,
    window::WindowFocused,
};
use nova_gameplay::{
    prelude::{Chart, Jobs},
    PauseStates,
};
use nova_input::prelude::InputBindings;
use nova_ship::prelude::HeldPart;

use crate::{
    hull::{
        drag_hull_part_preview, hull_input, scroll_hull_panel, HullCameraMarker, HullOrbit,
        HullPartPreview, HullPartPreviewImage, HullRuntime, HullScrollMarker, HullViewSubject,
        HullViewType, HullViewportMarker, SectionDeleteCommand, SectionRecoveryCommand,
    },
    map::{map_input, MapCameraMarker, MapOrbit, MapRuntime},
    pane::InterfacePaneType,
};

fn wheel_app(pane: InterfacePaneType) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin))
        .insert_state(PauseStates::Interface)
        .insert_resource(pane)
        .init_resource::<InputBindings>()
        .init_resource::<HoverMap>()
        .add_systems(PreUpdate, update_is_hovered);
    app
}

fn hull_wheel_app() -> (App, Entity) {
    let mut app = wheel_app(InterfacePaneType::Hull);
    app.insert_resource(HullRuntime {
        active: true,
        ..default()
    })
    .init_resource::<HeldPart>()
    .init_resource::<HullPartPreview>()
    .init_resource::<HullViewSubject>()
    .add_message::<SectionDeleteCommand>()
    .add_message::<SectionRecoveryCommand>()
    .add_systems(Update, (hull_input, scroll_hull_panel));
    let orbit = app
        .world_mut()
        .spawn((
            HullCameraMarker,
            HullOrbit {
                theta: 0.0,
                phi: 0.0,
                radius: 100.0,
                center: Vec3::ZERO,
                center_target: Vec3::ZERO,
                center_home: Vec3::ZERO,
                centered_on: None,
            },
        ))
        .id();
    (app, orbit)
}

fn point_at(app: &mut App, target: Entity) {
    let mut hover = app.world_mut().resource_mut::<HoverMap>();
    let mouse = hover.0.entry(PointerId::Mouse).or_default();
    mouse.clear();
    mouse.insert(target, HitData::new(Entity::PLACEHOLDER, 0.0, None, None));
}

fn wheel(app: &mut App, unit: MouseScrollUnit, y: f32) {
    app.world_mut().write_message(MouseWheel {
        unit,
        x: 0.0,
        y,
        window: Entity::PLACEHOLDER,
        phase: TouchPhase::Moved,
    });
}

#[test]
fn wheel_zooms_hull_only_when_the_viewport_receives_the_pointer_hit() {
    let (mut app, orbit) = hull_wheel_app();
    let viewport = app
        .world_mut()
        .spawn((HullViewportMarker, Hovered::default()))
        .id();
    let details = app
        .world_mut()
        .spawn((
            HullScrollMarker,
            ScrollPosition::default(),
            Hovered::default(),
        ))
        .id();
    let dialogue = app.world_mut().spawn_empty().id();

    point_at(&mut app, details);
    wheel(&mut app, MouseScrollUnit::Line, -1.0);
    app.update();
    assert_eq!(
        app.world().get::<ScrollPosition>(details).unwrap().0.y,
        60.0
    );
    assert_eq!(app.world().get::<HullOrbit>(orbit).unwrap().radius, 100.0);

    // The topmost dialogue receives the hit, so neither Hull surface has hover.
    point_at(&mut app, dialogue);
    wheel(&mut app, MouseScrollUnit::Line, -1.0);
    app.update();
    assert_eq!(app.world().get::<HullOrbit>(orbit).unwrap().radius, 100.0);

    point_at(&mut app, viewport);
    wheel(&mut app, MouseScrollUnit::Pixel, 15.0);
    app.update();
    let radius = app.world().get::<HullOrbit>(orbit).unwrap().radius;
    assert!((radius - 97.0).abs() < 0.001, "Hull radius is {radius}");
}

#[test]
fn wheel_zooms_map_with_the_sum_of_normalized_line_and_pixel_travel() {
    let mut app = wheel_app(InterfacePaneType::Map);
    app.init_resource::<Chart>()
        .init_resource::<Jobs>()
        .init_resource::<MapRuntime>()
        .add_systems(Update, map_input);
    let orbit = app
        .world_mut()
        .spawn((
            MapCameraMarker,
            MapOrbit {
                theta: 0.0,
                phi: 0.0,
                radius: 100.0,
                center: Vec3::ZERO,
            },
            Transform::default(),
        ))
        .id();

    wheel(&mut app, MouseScrollUnit::Line, 1.0);
    wheel(&mut app, MouseScrollUnit::Pixel, 15.0);
    app.update();
    let radius = app.world().get::<MapOrbit>(orbit).unwrap().radius;
    assert!((radius - 85.0).abs() < 0.001, "Map radius is {radius}");
}

#[test]
fn wheel_over_the_catalogue_preview_scrolls_its_details() {
    let (mut app, orbit) = hull_wheel_app();
    app.world_mut().resource_mut::<HullRuntime>().view = HullViewType::Catalogue;
    app.add_message::<WindowFocused>()
        .add_systems(Update, drag_hull_part_preview);
    let details = app
        .world_mut()
        .spawn((
            HullScrollMarker,
            ScrollPosition::default(),
            Hovered::default(),
        ))
        .id();
    let preview = app
        .world_mut()
        .spawn((HullPartPreviewImage, Hovered::default(), ChildOf(details)))
        .id();

    point_at(&mut app, preview);
    wheel(&mut app, MouseScrollUnit::Pixel, -15.0);
    app.update();
    assert_eq!(
        app.world().get::<ScrollPosition>(details).unwrap().0.y,
        15.0
    );
    assert_eq!(app.world().get::<HullOrbit>(orbit).unwrap().radius, 100.0);
}
