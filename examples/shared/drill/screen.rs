//! The drill's screen: a 1920x1080 GPU image in place of the window.
//!
//! Drills run on a virtual X server, which copies every presented pixel on the
//! CPU: tens of milliseconds a frame at 1080p that no player pays. Bevy
//! presents a window only while a camera draws to it, so every camera is aimed
//! at an image of the window's size, pointers follow, and nothing is presented.
//! The shading, the interface and pipelined rendering stay what they are.
//!
//! A present is also what stops the CPU from running ahead of the GPU, so the
//! render world waits for the previous frame's GPU work instead. A frame that
//! is slow on the GPU stays slow in the log.

use bevy::{
    camera::{CameraUpdateSystems, NormalizedRenderTarget, RenderTarget, ShadowLodOrigin},
    picking::{pointer::PointerLocation, PickingSystems},
    prelude::*,
    render::{
        render_resource::PollType,
        renderer::{RenderDevice, RenderQueue},
        view::screenshot::{save_to_disk, Screenshot},
        Render, RenderApp, RenderSystems,
    },
    ui::IsDefaultUiCamera,
    window::{PresentMode, PrimaryWindow, WindowRef},
    winit::WinitSettings,
};
use nova_gameplay::prelude::new_render_target_image;

/// The size every drill draws at unless it resizes the window itself.
pub const SCREEN: UVec2 = UVec2::new(1920, 1080);

/// The image the cameras draw to.
#[derive(Resource)]
pub(super) struct Screen(Handle<Image>);

/// Marks an [`IsDefaultUiCamera`] this module placed, so the game's own marker
/// is never removed.
#[derive(Component)]
struct ScreenUiCamera;

pub(super) fn plugin(app: &mut App) {
    let image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(new_render_target_image(SCREEN));
    app.insert_resource(Screen(image));
    // Bevy holds an unfocused window at 60 Hz, and no window has the focus on
    // a server with no window manager.
    app.insert_resource(WinitSettings::continuous());
    app.add_systems(Startup, size_the_window);
    if std::env::var_os("NOVA_DRILL_SHOTS").is_some() {
        app.add_systems(Update, shoot_the_screen);
    }
    app.add_systems(
        PostUpdate,
        (follow_the_window, retarget_cameras, mark_the_shadow_origin)
            .chain()
            .before(CameraUpdateSystems),
    );
    app.add_systems(
        PreUpdate,
        retarget_pointers
            .after(PickingSystems::ProcessInput)
            .before(PickingSystems::Backend),
    );
    app.get_sub_app_mut(RenderApp)
        .expect("drill: a drill renders")
        .add_systems(
            Render,
            wait_for_the_last_frame.in_set(RenderSystems::Cleanup),
        );
}

fn size_the_window(window: Option<Single<&mut Window, With<PrimaryWindow>>>) {
    let mut window = window.expect("drill: a drill has a window");
    window.resolution.set(SCREEN.x as f32, SCREEN.y as f32);
    window.present_mode = PresentMode::Immediate;
}

/// Keep the image the window's size. Bevy re-reads a target's size only when
/// the camera changes, so the projections are touched with it.
fn follow_the_window(
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    screen: Res<Screen>,
    mut images: ResMut<Assets<Image>>,
    mut cameras: Query<(&RenderTarget, &mut Projection)>,
) {
    let Some(size) = window.map(|window| window.physical_size().max(UVec2::ONE)) else {
        return;
    };
    if images
        .get(&screen.0)
        .is_some_and(|image| image.size() == size)
    {
        return;
    }
    images
        .insert(&screen.0, new_render_target_image(size))
        .expect("drill: the screen image keeps its handle");
    for (target, mut projection) in &mut cameras {
        if matches!(target, RenderTarget::Image(image) if image.handle == screen.0) {
            projection.set_changed();
        }
    }
}

/// Aim every primary-window camera at the image. `bevy_ui` falls back to the
/// highest camera on the WINDOW, which is then none, so the one it would have
/// picked is marked unless the game marks its own.
fn retarget_cameras(
    mut commands: Commands,
    screen: Res<Screen>,
    primary: Query<Entity, With<PrimaryWindow>>,
    mut cameras: Query<(
        Entity,
        &Camera,
        &mut RenderTarget,
        Has<IsDefaultUiCamera>,
        Has<ScreenUiCamera>,
    )>,
) {
    for (.., mut target, _, _) in &mut cameras {
        let windowed = match &*target {
            RenderTarget::Window(WindowRef::Primary) => true,
            RenderTarget::Window(WindowRef::Entity(window)) => primary.contains(*window),
            _ => false,
        };
        if windowed {
            *target = RenderTarget::Image(screen.0.clone().into());
        }
    }
    let game_marked = cameras.iter().any(|(.., marked, ours)| marked && !ours);
    let fallback = cameras
        .iter()
        .filter(|(_, _, target, ..)| {
            matches!(&**target, RenderTarget::Image(image) if image.handle == screen.0)
        })
        .max_by_key(|(entity, camera, ..)| (camera.order, *entity))
        .map(|(entity, ..)| entity);
    for (entity, _, _, marked, ours) in &cameras {
        let keep = !game_marked && Some(entity) == fallback;
        if ours && !keep {
            commands
                .entity(entity)
                .remove::<(IsDefaultUiCamera, ScreenUiCamera)>();
        }
        if keep && !marked {
            commands
                .entity(entity)
                .insert((IsDefaultUiCamera, ScreenUiCamera));
        }
    }
}

/// With `NOVA_DRILL_SHOTS` set, save what the screen shows every ten seconds as
/// `<out>/shot-<seconds>.png`. The read-back costs a slow frame, so a run that
/// is measured leaves it unset.
pub(super) fn shoot_the_screen(
    mut commands: Commands,
    screen: Res<Screen>,
    log: Res<super::DrillLog>,
    real: Res<Time<Real>>,
    mut taken: Local<u32>,
) {
    let due = real.elapsed_secs() as u32 / 10;
    if due <= *taken {
        return;
    }
    *taken = due;
    commands
        .spawn(Screenshot::image(screen.0.clone()))
        .observe(save_to_disk(
            log.out.join(format!("shot-{:03}.png", due * 10)),
        ));
}

/// With `NOVA_DRILL_SHOTS` set, save what the screen shows now as
/// `<out>/<name>.png`.
pub fn snap(world: &mut World, name: &str) {
    if std::env::var_os("NOVA_DRILL_SHOTS").is_none() {
        return;
    }
    let path = world
        .resource::<super::DrillLog>()
        .out
        .join(format!("{name}.png"));
    let screen = world.resource::<Screen>().0.clone();
    world
        .spawn(Screenshot::image(screen))
        .observe(save_to_disk(path));
}

/// Bevy takes a point light's shadow detail from the lowest window camera.
/// Name the camera it would have taken: with none on the window it takes any,
/// the target inset's included.
fn mark_the_shadow_origin(
    mut commands: Commands,
    screen: Res<Screen>,
    cameras: Query<(Entity, &RenderTarget, Has<ShadowLodOrigin>), With<Camera>>,
) {
    let origin = cameras
        .iter()
        .filter(|(_, target, _)| {
            matches!(target, RenderTarget::Image(image) if image.handle == screen.0)
        })
        .map(|(entity, ..)| entity)
        .min();
    for (entity, _, marked) in &cameras {
        if marked && Some(entity) != origin {
            commands.entity(entity).remove::<ShadowLodOrigin>();
        } else if !marked && Some(entity) == origin {
            commands.entity(entity).insert(ShadowLodOrigin);
        }
    }
}

/// UI picking only tests cameras whose target equals the pointer's.
fn retarget_pointers(
    screen: Res<Screen>,
    primary: Query<Entity, With<PrimaryWindow>>,
    mut pointers: Query<&mut PointerLocation>,
) {
    for mut pointer in &mut pointers {
        let on_window = pointer.location.as_ref().is_some_and(|location| {
            matches!(
                &location.target,
                NormalizedRenderTarget::Window(window) if primary.contains(window.entity())
            )
        });
        if !on_window {
            continue;
        }
        if let Some(location) = pointer.location.as_mut() {
            location.target = NormalizedRenderTarget::Image(screen.0.clone().into());
        }
    }
}

/// Block until the GPU has finished the frame before this one.
fn wait_for_the_last_frame(
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut last: Local<Option<PollType>>,
) {
    let this = PollType::Wait {
        submission_index: Some(queue.submit([])),
        timeout: None,
    };
    if let Some(last) = last.replace(this) {
        device.poll(last).expect("drill: the GPU answers");
    }
}
