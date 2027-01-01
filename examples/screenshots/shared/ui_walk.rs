//! The pointer-gesture kit the menu, picker and editor walks share.
//!
//! Every gesture is a real pointer gesture, the way `examples/systems/menu_picker.rs`
//! does it: the pointer is moved to the widget's own screen position (resolved
//! from its `Name`) and pressed and released there. Nothing is reached by
//! triggering its observer, so a panel that stopped opening on a click fails the
//! run instead of quietly producing the previous shot again. Widgets act on
//! `Activate`, which fires on RELEASE over the same node, so every click here
//! spans two beats.
//!
//! Every beat THIS KIT builds waits on the app rather than on a frame count:
//! the widget laid out, the picking pointer registering the press, the editor
//! solving a placement, the camera reaching its pose. A frame is not a unit of
//! work - the same count was milliseconds on a workstation and most of a second
//! under lavapipe, and said nothing about whether the app had finished
//! reacting. The kit counts frames in one place, the aim beat of `drag_block`,
//! because nothing reports which slot a held block is aimed at. The only other
//! frame count a walk built on it should need is pre-SHOT stillness, which is
//! what `SETTLE_FRAMES` is for.
//!
//! Included by each walk with
//! `#[cfg(feature = "debug")] #[path = "shared/ui_walk.rs"] mod ui_walk;` -
//! everything here is script-only, so the whole module sits behind ONE gate at
//! the `mod` instead of an attribute per item. It lives one level down on
//! purpose - `catalog_matches_disk`
//! (`crates/nova_probe_cli/tests/catalog_drift.rs`) treats every `.rs` DIRECTLY
//! under a category dir as a cataloged example, so a sibling `ui_walk.rs` would
//! fail the catalog check.

// Each walk includes the whole kit and uses the part its script needs; the
// unused half is not dead code, it is another walk's tool.
#![allow(
    dead_code,
    reason = "one source, many example targets: what one producer leaves unused another needs, so no single build can fulfil an expectation"
)]

use std::sync::Arc;

use bevy::prelude::*;
use nova_protocol::{nova_debug::harness::Predicate, prelude::*};

/// Take the menu's version line out of shot.
///
/// The footer reads `v<version>+<commit>`, and the card sits behind every menu
/// modal with its bottom corner still in frame. A wiki figure can carry that
/// string - it is reshot with the page. Art the GAME SHIPS cannot: every
/// re-capture of a lesson would bake a different build id into the handbook,
/// which is the same reason `hide_status_bar` exists for the HUD.
///
/// Despawned rather than hidden, because nothing re-asserts it and a capture
/// process is throwaway.
pub fn hide_menu_version(world: &mut World) {
    let footers: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, name)| name.as_str() == "Menu Footer")
        .map(|(entity, _)| entity)
        .collect();
    for footer in footers {
        world.entity_mut(footer).despawn();
    }
}

/// Where the editor camera is put before the ship is built.
///
/// The editor's own camera sits at `(0, 50, 100)` m looking down the -Z axis,
/// dead on: from there every SIDE face of a section is exactly edge-on, so the
/// picking ray can only ever hit a top or a front face and a ship can only be
/// built as a stack toward the lens. Off the axis, the +X, +Y and +Z faces are
/// all hittable, which is what lets the editor walk lay out a spine.
pub const EDITOR_EYE: Meters3 = Meters3::new(44.4, 31.7, 72.5);

/// What the editor camera looks at.
///
/// NOT the built ship's centre: the rail owns the left edge of the frame, so a
/// ship centred in the WINDOW sits left of centre in the picture. The look point
/// is pushed a little over 10 m along the camera's screen-left, which slides
/// the ship the same distance right into the free part of the frame. (The push
/// was sized against the rail PLUS the 280 px component drawer; the drawer is
/// gone, so it now clears more room than it has to.)
pub const EDITOR_LOOK: Meters3 = Meters3::new(6.2, 2.5, 5.0);

/// How close the camera has to be to [`EDITOR_EYE`] before a beat calls the
/// build pose reached. Compared against the camera Transform, so it is an
/// engine world-unit figure. Loose enough for float drift through the
/// enforcer, far tighter than the distance to the gallery's parking spot.
const POSE_EPSILON: f32 = 1e-2;

/// Put the editor's camera on [`EDITOR_EYE`] and PIN it there.
///
/// Pinned with a `ScriptedCameraPose` - the same component the scenario
/// `SetCamera` action and the scene captures use - rather than by writing the
/// Transform once. The editor camera is a free-fly WASD camera, and that
/// controller's state machine rewrites the Transform every frame whether or not
/// any key is down (removing the component does not stop it: its private state
/// survives), so a one-shot set is gone by the next frame. It was, and every
/// section the build placed landed on the face the ORIGINAL pose saw.
///
/// The pose is APPLIED by the loader's enforcer a system later, which is why
/// the beat that calls this holds on [`the_build_camera_is_posed`].
pub fn pose_editor_camera(world: &mut World) {
    let camera = world
        .query_filtered::<Entity, With<Camera3d>>()
        .iter(world)
        .next()
        .expect("the editor is up, so it has a 3D camera");
    world.entity_mut(camera).insert(ScriptedCameraPose {
        position: EDITOR_EYE,
        look_at: EDITOR_LOOK,
    });
}

/// Let the gallery park the editor camera on its isolated preview stage.
///
/// The scripted build pose must not survive while the gallery is open. It
/// otherwise overwrites the gallery's parked transform every frame and draws
/// the real ship behind the preview tiles, unlike the ordinary game editor.
pub fn release_editor_camera_pose(world: &mut World) {
    let cameras: Vec<Entity> = world
        .query_filtered::<Entity, With<Camera3d>>()
        .iter(world)
        .collect();
    for camera in cameras {
        world.entity_mut(camera).remove::<ScriptedCameraPose>();
    }
}

/// Fail the capture walk if the gallery did not move the editor camera away
/// from the build area.
pub fn assert_gallery_camera_is_parked(world: &mut World) {
    let heights: Vec<f32> = world
        .query_filtered::<&Transform, With<Camera3d>>()
        .iter(world)
        .map(|camera| camera.translation.y)
        .collect();
    assert!(
        a_camera_is_parked(world),
        "the open gallery must park its camera at least {GALLERY_PARK_CLEARANCE:?} above the \
         build pose, away from the preview ship; the cameras stood at {heights:?} engine units"
    );
}

/// How far above the build pose a camera has to stand before the walk calls it
/// parked on the gallery's own stage.
///
/// Measured from [`EDITOR_EYE`] rather than from the world floor, because the
/// gallery stands its stage a fixed clearance above whatever the DOCUMENT
/// holds, not at a fixed altitude: a flat figure went stale the day the stage
/// started following the document, and the walk then waited thirty seconds for
/// a camera that had already parked 3.4 km up. A kilometre is far more than any
/// build reaches and far less than the clearance the editor guarantees.
const GALLERY_PARK_CLEARANCE: Meters = Meters(1_000.0);

/// Whether a 3D camera stands off the build area.
///
/// One rule, read by the predicate that ADVANCES the beat and by the assert
/// that then states it. Reading the first camera in one and any camera in the
/// other let the walk advance on one camera and fail on a different one.
fn a_camera_is_parked(world: &World) -> bool {
    let floor = (EDITOR_EYE.y() + GALLERY_PARK_CLEARANCE).to_engine();
    world
        .try_query_filtered::<&Transform, With<Camera3d>>()
        .is_some_and(|mut cameras| {
            cameras
                .iter(world)
                .any(|camera| camera.translation.y > floor)
        })
}

/// Advance once the gallery has parked the editor camera off the build area -
/// what [`assert_gallery_camera_is_parked`] then states as a claim.
pub fn the_gallery_camera_is_parked() -> Arc<Predicate> {
    Arc::new(a_camera_is_parked)
}

/// Whether the gallery is open and where the cameras stand, so a park that
/// never happens says which half of the gate is missing.
pub fn gallery_camera_diagnosis(world: &World) -> String {
    let heights: Vec<f32> = world
        .try_query_filtered::<&Transform, With<Camera3d>>()
        .map(|mut cameras| cameras.iter(world).map(|at| at.translation.y).collect())
        .unwrap_or_default();
    let open = world
        .get_resource::<EditorProbe>()
        .is_some_and(|probe| probe.gallery_open);
    format!("the gallery is open: {open}; the cameras stand at {heights:?}")
}

/// Advance once the editor camera has REACHED the scripted build pose.
///
/// [`pose_editor_camera`] pins the pose; the loader's enforcer applies it a
/// system later. A beat that aims through the camera before then projects its
/// target through whatever pose the camera still holds - the gallery's parking
/// spot, a thousand world units up - and misses the ship entirely.
pub fn the_build_camera_is_posed() -> Arc<Predicate> {
    Arc::new(|world: &World| {
        world
            .try_query_filtered::<&Transform, With<Camera3d>>()
            .is_some_and(|mut cameras| {
                cameras.iter(world).any(|camera| {
                    camera
                        .translation
                        .abs_diff_eq(EDITOR_EYE.to_engine(), POSE_EPSILON)
                })
            })
    })
}

/// Count the sections on the ship being EDITED.
///
/// The probe's own list, scoped to the edit context, NOT a sweep of every
/// `SectionMarker` in the world: a new document opens seeded with the stock
/// range (`node.rs`), so a sweep counts ten other hulls along with the one the
/// walk built. Zero before the editor is up.
///
/// `&World`, so one counter serves both the beats that read it and the
/// predicates that wait on it.
pub fn count_sections(world: &World) -> usize {
    world
        .get_resource::<EditorProbe>()
        .map_or(0, |probe| probe.ship.len())
}

/// Advance once the ship being edited HAS a section - what founding a blank
/// ship leaves behind.
pub fn the_ship_is_up() -> Arc<Predicate> {
    Arc::new(|world: &World| count_sections(world) > 0)
}

/// Advance once the editor is inside a ship - what Add Ship does.
pub fn the_editor_is_inside_a_ship() -> Arc<Predicate> {
    Arc::new(|world: &World| {
        world
            .get_resource::<EditorProbe>()
            .is_some_and(|probe| probe.inside.is_some())
    })
}

/// Advance once Play would hand off - the editor is out at the scenario node,
/// which is the only place Play compiles the document from.
pub fn the_editor_can_play() -> Arc<Predicate> {
    Arc::new(|world: &World| {
        world
            .get_resource::<EditorProbe>()
            .is_some_and(|probe| probe.can_play)
    })
}

/// Where a founding click lands, in logical pixels on the 1920x1080 capture
/// window: clear of the ship, the Hierarchy, the Inspector down the right edge,
/// and the browser strip along the bottom (it starts at y 878), so nothing is
/// under the pointer - which is the editor's own test for "found here".
pub const FOUND_CLICK: Vec2 = Vec2::new(1300.0, 800.0);

/// The derived skin, on the ship the walk is building.
pub fn the_skin_is_on() -> Arc<Predicate> {
    Arc::new(|world: &World| {
        world
            .try_query_filtered::<(), With<ShipSkinMarker>>()
            .is_some_and(|mut plates| plates.iter(world).next().is_some())
    })
}

/// The section count a [`Gestures::place`] beat measured before its gesture, so
/// the beat after it can wait for exactly one more.
///
/// Inserted on first use rather than registered by each walk: this kit is
/// `#[path]`-included, and a resource three examples had to remember to add
/// would be three chances to forget one.
#[derive(Resource, Default)]
pub struct BuildTally(pub usize);

/// Advance once the ship carries one more section than the last [`BuildTally`].
pub fn the_section_landed() -> Arc<Predicate> {
    Arc::new(|world: &World| {
        world
            .get_resource::<BuildTally>()
            .is_some_and(|tally| count_sections(world) == tally.0 + 1)
    })
}

/// Where to point the pointer to hit the `face` face of the section mounted at
/// `section`, in logical pixels.
///
/// Aims just INSIDE the face (sections are one BUILD-GRID cell apart, which is
/// one engine world unit, so a face sits half a cell out): a ray to a point on
/// the face plane itself grazes it, and the editor places nothing without a hit
/// normal. `world_to_viewport` answers in logical pixels, which is the space
/// [`move_cursor`] takes.
pub fn aim_at_face(world: &mut World, section: Vec3, face: Vec3) -> Vec2 {
    let target = section + face * 0.49;
    let camera_entity = world
        .query_filtered::<Entity, With<Camera3d>>()
        .iter(world)
        .next()
        .expect("the editor is up, so it has a 3D camera");
    let camera = world
        .get::<Camera>(camera_entity)
        .expect("a 3D camera has a Camera");
    let camera_transform = world
        .get::<GlobalTransform>(camera_entity)
        .expect("a camera has a global transform");
    camera
        .world_to_viewport(camera_transform, target)
        .unwrap_or_else(|err| panic!("the point {target} must be on screen for the shot: {err}"))
}

/// The two gesture shapes the walks are written in: a click on a WIDGET, and a
/// click on the SHIP.
///
/// An extension trait rather than free functions so a gesture reads in the
/// script as one line, the way `examples/ui/editor.rs` writes its ship clicks -
/// a press and a release spelled out at every call site buried what the walk
/// actually does.
pub trait Gestures: Sized {
    /// Press and release the pointer over the named widget, once it is on
    /// screen. Widgets act on `Activate`, which fires on RELEASE over the same
    /// node.
    ///
    /// The layout wait is the one a frame count hid: `click_named` warns and
    /// CONTINUES when the name resolves to nothing, so a press fired at a panel
    /// that has not laid out yet is a beat silently lost and the walk fails
    /// somewhere else.
    ///
    /// The one-line spelling of `AutopilotPlugin::click_named` on a gesture
    /// deadline: this trait exists for the name, not for a second behavior.
    fn click(self, label: &str, name: &str) -> Self;

    /// Bring `target` wholly into `viewport` with the harness wheel, then hold
    /// until it is there. The pointer rests on the viewport first, because the
    /// wheel goes to the hovered one.
    fn scroll_into_view(self, label: &str, target: &'static str, viewport: &'static str) -> Self;

    /// [`scroll_into_view`](Self::scroll_into_view), then
    /// [`click`](Self::click) on `target`.
    fn click_scrolled(self, label: &str, target: &'static str, viewport: &'static str) -> Self;

    /// Place a section on the ship: aim at the `face` face of the section
    /// mounted at `on`, press, release. The editor acts on `PointerPress`, so
    /// the press does the work and the release only lets go.
    ///
    /// The aim holds until the EDITOR has solved a placement there, and the
    /// last beat until the section has landed - so a gesture that missed its
    /// face fails at that gesture rather than three shots later on a thin ship.
    fn place(self, label: &str, on: Vec3, face: Vec3) -> Self;

    /// Arm `prototype` through the parts gallery - the editor's only parts
    /// picker. The gallery owns the keyboard while it is up, so the walk types
    /// the catalog id to narrow the grid to one tile, then Enter to focus it
    /// and Enter again to place it (which closes the gallery).
    fn arm(self, label: &str, prototype: &str) -> Self;

    /// FOUND a blank ship: with a part armed, click empty space. The editor
    /// drops the first section at the ship's own origin, because a blank ship
    /// has no view for a mate ray to hit.
    fn found(self, label: &str) -> Self;

    /// Narrow the block palette, through the value the filter box writes.
    fn filter_palette(self, text: &'static str) -> Self;

    /// Carry a block by the pointer from the widget `from` names to the point
    /// `to` gives, and let go. Both are read when the beat starts, because a
    /// drop reflows the canvas and mints the names the next drag aims at.
    ///
    /// `held` adds beats while the block is in the air. A press that missed
    /// fails at the lift, and a drop that missed at `landed`.
    fn drag_block(
        self,
        label: &str,
        from: BlockName,
        to: BlockPoint,
        held: impl FnOnce(Self) -> Self,
        landed: Arc<Predicate>,
    ) -> Self;
}

/// The widget a block drag starts on, read when the beat starts.
pub type BlockName = Arc<dyn Fn(&World) -> String + Send + Sync>;

/// Where a block drag ends, read when the beat starts.
pub type BlockPoint = Arc<dyn Fn(&World) -> Option<Vec2> + Send + Sync>;

/// How far past the press a drag moves to lift the block: past the canvas's
/// start distance, and still on the block.
const BLOCK_LIFT: Vec2 = Vec2::new(12.0, 12.0);

/// Frames the aim beat holds, for the slots to light and the gap to open.
const BLOCK_AIM_FRAMES: u32 = 4;

/// The widget a walk knows at compile time, as the start of a drag.
pub fn block_named(name: &'static str) -> BlockName {
    Arc::new(move |_: &World| name.to_string())
}

/// The middle of the named widget, as the end of a drag.
pub fn block_centre(name: impl Fn(&World) -> String + Send + Sync + 'static) -> BlockPoint {
    Arc::new(move |world: &World| ui_node_centre(world, &name(world)))
}

/// The middle of the block canvas, clear of the flow when a script is short.
pub fn canvas_middle() -> BlockPoint {
    block_centre(|_| "Block Canvas".to_string())
}

/// Frames between scroll corrections while a target is out of its viewport.
const SCROLL_RETRY_FRAMES: u32 = 6;

/// Slack for rect comparisons, in logical pixels: layout rounds each node edge
/// to a device pixel, so a child may end one pixel past its parent's rect.
pub const RECT_SLACK: f32 = 1.0;

/// Whether `inner` lies inside `outer`, within [`RECT_SLACK`].
pub fn rect_within(outer: Rect, inner: Rect) -> bool {
    inner.min.x >= outer.min.x - RECT_SLACK
        && inner.min.y >= outer.min.y - RECT_SLACK
        && inner.max.x <= outer.max.x + RECT_SLACK
        && inner.max.y <= outer.max.y + RECT_SLACK
}

/// Advance once `target` lies wholly inside `viewport`.
fn in_view(target: &'static str, viewport: &'static str) -> Arc<Predicate> {
    Arc::new(move |world: &World| {
        ui_node_rect(world, target)
            .zip(ui_node_rect(world, viewport))
            .is_some_and(|(target, viewport)| rect_within(viewport, target))
    })
}

/// Scroll `viewport` by the gap that keeps `target` out of view, in the wheel's
/// own unit. Positive moves the content down.
///
/// The wheel reads logical pixels of the node tree and the rects are window
/// pixels, so the gap is divided by the interface scale. A target that is
/// already inside costs nothing.
fn scroll_gap(world: &mut World, target: &str, viewport: &str) {
    let (Some(target), Some(viewport)) =
        (ui_node_rect(world, target), ui_node_rect(world, viewport))
    else {
        return;
    };
    let gap = if target.max.y > viewport.max.y {
        viewport.max.y - target.max.y
    } else if target.min.y < viewport.min.y {
        viewport.min.y - target.min.y
    } else {
        return;
    };
    let ui_scale = world.get_resource::<UiScale>().map_or(1.0, |scale| scale.0);
    scroll_pixels(gap / ui_scale)(world);
}

impl Gestures for nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    fn click(self, label: &str, name: &str) -> Self {
        self.click_named(label, name, pointer_released(), BEAT_DEADLINE_SECS)
    }

    fn scroll_into_view(self, label: &str, target: &'static str, viewport: &'static str) -> Self {
        self.step(format!("{label}: the target is up"))
            .until(ui_node_present(target))
            .diagnose(ui_node_diagnosis(target))
            .deadline(BEAT_DEADLINE_SECS)
            .add()
            .step(format!("{label}: rest the pointer on the viewport"))
            .on_enter(hover_named(viewport))
            .until(pointer_over_node(viewport))
            .diagnose(pointer_hover_diagnosis(viewport))
            .deadline(BEAT_DEADLINE_SECS)
            .add()
            .step(format!("{label}: scroll"))
            .on_enter(move |world: &mut World| scroll_gap(world, target, viewport))
            // The first turn can fall short (a clamped end, a unit this guess
            // missed), so the gap is measured again every few frames.
            .each(move |world: &mut World, _, frame| {
                if frame % SCROLL_RETRY_FRAMES == SCROLL_RETRY_FRAMES - 1 {
                    scroll_gap(world, target, viewport);
                }
            })
            .until(in_view(target, viewport))
            .deadline(BEAT_DEADLINE_SECS)
            .add()
            .step(format!("{label}: let the scroll settle"))
            .until(frames(2))
            .add()
    }

    fn click_scrolled(self, label: &str, target: &'static str, viewport: &'static str) -> Self {
        self.scroll_into_view(label, target, viewport)
            .click(label, target)
    }

    fn filter_palette(self, text: &'static str) -> Self {
        self.step(format!("filter the palette for {text}"))
            .on_enter(move |world: &mut World| {
                let mut fields = world.query::<(&Name, &mut nova_ui::prelude::TextFieldValue)>();
                for (name, mut value) in fields.iter_mut(world) {
                    if name.as_str() == "Palette Filter" {
                        value.0 = text.to_string();
                    }
                }
            })
            .until(frames(BLOCK_AIM_FRAMES))
            .add()
    }

    fn drag_block(
        self,
        label: &str,
        from: BlockName,
        to: BlockPoint,
        held: impl FnOnce(Self) -> Self,
        landed: Arc<Predicate>,
    ) -> Self {
        let aim = from.clone();
        let hover = from.clone();
        let lift = from;
        let carried = self
            .step(format!("{label}: reach"))
            .on_enter(move |world: &mut World| {
                let name = aim(world);
                hover_named(name)(world);
            })
            .until(Arc::new(move |world: &World| {
                pointer_over_node(hover(world))(world)
            }))
            .deadline(BEAT_DEADLINE_SECS)
            .add()
            .step(format!("{label}: press"))
            .on_enter(press_mouse(MouseButton::Left))
            .until(pointer_pressed())
            .deadline(BEAT_DEADLINE_SECS)
            .add()
            .step(format!("{label}: lift"))
            .on_enter(move |world: &mut World| {
                let name = lift(world);
                let point = ui_node_centre(world, &name).expect("the block is still on screen");
                move_cursor(point + BLOCK_LIFT)(world);
            })
            .until(Arc::new(|world: &World| {
                world
                    .get_resource::<EditorProbe>()
                    .is_some_and(|probe| probe.shell.dragged.is_some())
            }))
            .deadline(BEAT_DEADLINE_SECS)
            .add()
            .step(format!("{label}: carry"))
            .on_enter(move |world: &mut World| {
                let point = to(world).expect("the target is on screen");
                move_cursor(point)(world);
            })
            .until(frames(BLOCK_AIM_FRAMES))
            .add();
        held(carried)
            .step(format!("{label}: drop"))
            .on_enter(release_mouse(MouseButton::Left))
            .until(landed)
            .deadline(BEAT_DEADLINE_SECS)
            .add()
    }

    fn place(self, label: &str, on: Vec3, face: Vec3) -> Self {
        self.step(format!("{label}: aim"))
            .on_enter(move |world: &mut World| {
                let at = aim_at_face(world, on, face);
                move_cursor(at)(world);
                let count = count_sections(world);
                world.insert_resource(BuildTally(count));
            })
            .until(editor_placement_solved())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: press"))
            .on_enter(press_mouse(MouseButton::Left))
            .until(pointer_pressed())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: release"))
            .on_enter(release_mouse(MouseButton::Left))
            .until(pointer_released())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            // Per-gesture, not just the total at the end: a short final count
            // says the build missed, this says WHICH gesture missed.
            .step(format!("{label}: it built"))
            .until(the_section_landed())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: count"))
            .on_enter(|world: &mut World| {
                let sections = count_sections(world);
                info!("editor build: {sections} sections");
            })
            .add()
    }

    fn found(self, label: &str) -> Self {
        self.step(format!("{label}: point at empty space"))
            .on_enter(|world: &mut World| {
                move_cursor(FOUND_CLICK)(world);
                let count = count_sections(world);
                world.insert_resource(BuildTally(count));
            })
            // Nothing under the pointer is the editor's own founding test, and
            // "no placement to solve" is how it says so.
            .until(editor_placement_clear())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: press"))
            .on_enter(press_mouse(MouseButton::Left))
            .until(pointer_pressed())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: release"))
            .on_enter(release_mouse(MouseButton::Left))
            .until(pointer_released())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: it founded"))
            .until(the_section_landed())
            .deadline(STEP_DEADLINE_SECS)
            .add()
    }

    fn arm(self, label: &str, prototype: &str) -> Self {
        let filter = prototype.to_string();
        let narrowed = prototype.to_string();
        let armed = prototype.to_string();
        self.step(format!("{label}: release the scripted build camera"))
            .on_enter(release_editor_camera_pose)
            .add()
            .click(&format!("{label}: open the Ship menu"), "Ship Menu Button")
            .click(&format!("{label}: open the gallery"), "Parts Item")
            .step(format!("{label}: the gallery parked the camera"))
            .until(and(editor_gallery_open(), the_gallery_camera_is_parked()))
            .diagnose(gallery_camera_diagnosis)
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: verify the gallery camera"))
            .on_enter(assert_gallery_camera_is_parked)
            .add()
            // The filter takes the keyboard only once it has the caret.
            .step(format!("{label}: put the caret in the filter"))
            .on_enter(press_key(KeyCode::Slash))
            .until(editor_filter_focused())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: release /"))
            .on_enter(release_key(KeyCode::Slash))
            .add()
            // Typed, then WAITED on: the gallery's selection resolving to this
            // id through the live filter is the honest end of "type enough to
            // leave one tile".
            .step(format!("{label}: filter to `{prototype}`"))
            .on_enter(move |world: &mut World| type_text(filter.clone())(world))
            .until(editor_gallery_selected(narrowed))
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: Enter to focus"))
            .on_enter(press_key(KeyCode::Enter))
            .until(ui_node_present("Gallery Focus Card"))
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: release Enter"))
            .on_enter(release_key(KeyCode::Enter))
            .add()
            .step(format!("{label}: Enter to place"))
            .on_enter(press_key(KeyCode::Enter))
            .until(and(
                editor_gallery_closed(),
                editor_tool_is(EditorTool::Place(armed)),
            ))
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{label}: release Enter"))
            .on_enter(release_key(KeyCode::Enter))
            .add()
            .step(format!("{label}: the gallery closed"))
            .on_enter(|world: &mut World| {
                assert!(
                    ui_node_rect(world, "Parts Gallery").is_none(),
                    "placing from the gallery must close it - a shot taken with \
                     the overlay still up would be of the overlay"
                );
                pose_editor_camera(world);
            })
            // The camera has to REACH the build pose before the next beat aims
            // through it; the enforcer applies the pin a system later.
            .until(the_build_camera_is_posed())
            .deadline(STEP_DEADLINE_SECS)
            .add()
    }
}
