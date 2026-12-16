//! The Hull pane's placement ghost: the catalogue part in hand, shown as a
//! block at the free socket nearest the pointer, with its price or refusal
//! in a callout beside it, and the click that adds it.
//!
//! One solve a frame ([`update_hull_placement`]) feeds the ghost block, the
//! callout and the click, so a click adds what is on screen. The pointer's
//! ray picks the block under it ([`pick_hull_block`]); of that section's
//! targets ([`ghost_targets`]: free sockets open to space where the part
//! stands clear) the one nearest the hit ([`nearest_link_point`]) is the
//! point. A block with no target, such as one inside the hull, shows no
//! ghost. [`section_add_pose`] at the player's [`MountPose`] (R rolls the
//! part, F cycles its mating socket) gives the ghost's pose, and
//! [`section_add_fit`] at that pose with the payment and binding plan gives
//! the verdict: a valid one is the price, a refused one its tag word. The
//! Placing block gives how many parts come from the hold and how many the
//! click buys from the station at ask, so a part whose recipe the hold
//! cannot cover is bought and placed in one click. A click on a valid ghost
//! raises the [`SectionAddCommand`] the add handler applies by the same
//! rule; a click on a refused one changes nothing and buzzes. With no part in hand, a click on a block selects its
//! section.
//!
//! Touch this module when changing how the ghost is aimed, drawn or
//! committed.

use std::hash::{DefaultHasher, Hash, Hasher};

use bevy::{
    camera::visibility::RenderLayers,
    picking::events::{PointerClick, PointerEnter, PointerLeave, PointerMove},
    prelude::*,
    shape::{Aabb3d, RayCast3d},
};
use nova_gameplay::{prelude::*, PauseStates};
use nova_input::prelude::{InputBindings, InputSources};
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::{metrics, text, TextRole},
    theme::UiColorType,
    widget::{ThemedFill, ThemedRadius, ThemedText},
};
use nova_world_base::prelude::largest_visitor;

use super::{
    rebuild::{StationSite, StationSiteType},
    refit::{add_refusal_tag, live_bindings, SectionAddCommand, SectionBindingRow},
    scene::{
        pick_lost_section, HullBlock, HullCameraMarker, HullLostBlock, HullRuntime, HullTargetFace,
        HullViewportMarker, HULL_BLOCK_FILL_SCALE,
    },
    sections::{block_fill_alpha, HullSectionView, HullSections},
    HULL_LAYER,
};
use crate::{icons::SectionIconType, pane::InterfacePaneType};

/// What a click on the view would add, solved under the pointer. Read by
/// [`hull_placement`] for a diagnostics overlay.
#[derive(Clone, Debug, PartialEq)]
pub struct HullPlacement {
    /// The design section id the part mounts on.
    pub section: String,
    /// The socket id of that section the part mates.
    pub point: String,
    /// The catalogue part in hand.
    pub prototype: String,
    /// How the part mates the socket.
    pub mount: MountPose,
    /// The part's pose in ship-local space, or `None` when it has no socket
    /// to mount by.
    pub pose: Option<Transform>,
    /// Where the callout points, in ship-local space: the target socket.
    pub anchor: Vec3,
    /// The target socket's outward normal, in ship-local space.
    pub normal: Vec3,
    /// The price of a valid add, or the refusal's tag word.
    pub verdict: Result<String, String>,
    /// The payment a click makes: the hold's parts, the parts bought from
    /// the station at ask, and the price. `None` for a refused add.
    pub payment: Option<RecipePayment>,
}

/// The block under the pointer and the placement a click would add,
/// rebuilt every frame by [`update_hull_placement`].
#[derive(Resource, Default, Debug)]
pub(crate) struct HullPlacementPreview {
    /// The live section whose block the pointer is over.
    pub(crate) hovered: Option<Entity>,
    /// The lost section whose dark block the pointer is over, with no part
    /// in hand; `hovered` is empty then.
    pub(crate) hovered_lost: Option<String>,
    /// The placement of the part in hand, while one is aimed.
    pub(crate) placement: Option<HullPlacement>,
}

/// The ghost block in the schematic scene, for one catalogue part.
#[derive(Component)]
pub(crate) struct HullGhostBlock {
    prototype: String,
}

/// The ghost block's outline, in the valid or the refused colour.
#[derive(Component)]
pub(crate) struct HullGhostOutline;

/// The callout beside the ghost: the price or the refusal.
#[derive(Component)]
pub(crate) struct HullGhostCallout;

/// The `Name` of the ghost callout, for driven runs.
pub const HULL_GHOST_CALLOUT: &str = "HullGhostCallout";

/// The callout's offset right of and below the point it names, in logical
/// pixels: clear of the selected section's code label, which sits level
/// with its badge.
const CALLOUT_OFFSET_PX: Vec2 = Vec2::new(12.0, 14.0);

/// The fit of one part at one point, and the targets of one section for one
/// part ([`ghost_targets`]), each kept while the ship, the section or point
/// and the part stay the same: a fit reads the socket graph and the exit
/// lanes of the whole ship, and the targets read every block, too much to
/// redo every frame.
#[derive(Default)]
pub(crate) struct GhostFitCache {
    key: Option<u64>,
    fit: Option<Result<(Vec3, Quat), SectionAddFaultType>>,
    targets_key: Option<u64>,
    targets: Vec<usize>,
}

/// Keep the pointer's place while it is over the view or a badge on it.
pub(crate) fn on_hull_viewport_enter(enter: On<PointerEnter>, mut runtime: ResMut<HullRuntime>) {
    runtime.pointer = Some(enter.pointer.position);
}

/// Follow the pointer while it moves over the view or a badge on it.
pub(crate) fn on_hull_viewport_move(moved: On<PointerMove>, mut runtime: ResMut<HullRuntime>) {
    runtime.pointer = Some(moved.pointer.position);
}

/// Forget the pointer when it leaves the view.
pub(crate) fn on_hull_viewport_leave(_leave: On<PointerLeave>, mut runtime: ResMut<HullRuntime>) {
    runtime.pointer = None;
}

/// Add the part in hand where the ghost stands, or select the live or lost
/// block under the pointer when no part is in hand.
///
/// With a part in hand a click on a badge places too, so the badge under a
/// small block does not swallow it. With none, a badge click is the badge's
/// own selection, and only a click on the bare view picks a block.
pub(crate) fn on_hull_viewport_click(
    click: On<PointerClick>,
    preview: Res<HullPlacementPreview>,
    held: Res<HeldPart>,
    mut runtime: ResMut<HullRuntime>,
    mut adds: MessageWriter<SectionAddCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    // The release of a press that was down when a key armed the capture: Bevy
    // aims it at the view, which the guard covers one frame too late to stop.
    if click.button != PointerButton::Primary || runtime.rebind_armed() {
        return;
    }
    if held.0.is_some() {
        commit_placement(&preview, &mut adds, bank.as_deref(), &mut commands);
        return;
    }
    if click.original_event_target() != click.entity {
        return;
    }
    if let Some(lost) = &preview.hovered_lost {
        pick_lost_section(&mut runtime, lost, bank.as_deref(), &mut commands);
    } else if let Some(hovered) = preview.hovered {
        if runtime.selected != Some(hovered) {
            runtime.selected = Some(hovered);
            play_menu_select(&mut commands, bank.as_deref());
        }
    }
}

/// Commit the solved placement on a click with a part in hand: a valid one
/// raises its [`SectionAddCommand`], whose apply plays the cue, a refused one
/// buzzes (the callout shows its tag), and no placement changes
/// nothing. A click on the view and a click on a section badge, which stops
/// the click there, both commit here.
pub(crate) fn commit_placement(
    preview: &HullPlacementPreview,
    adds: &mut MessageWriter<SectionAddCommand>,
    bank: Option<&SoundBank<UiSfx>>,
    commands: &mut Commands,
) {
    let Some(placement) = &preview.placement else {
        return;
    };
    match &placement.verdict {
        Ok(_) => {
            adds.write(SectionAddCommand {
                section: placement.section.clone(),
                point: placement.point.clone(),
                prototype: placement.prototype.clone(),
                mount: placement.mount,
            });
        }
        Err(_) => play_menu_deny(commands, bank),
    }
}

/// The ray into the schematic scene under the pointer at `pointer`, in
/// logical window pixels, or `None` when it is off the view.
///
/// The scene camera draws into an image whose pixels are the view node's
/// physical pixels, so the pointer is moved into the node's physical space
/// before the camera unprojects it.
fn view_ray(
    pointer: Vec2,
    camera: &Camera,
    camera_pose: &GlobalTransform,
    node: &ComputedNode,
    transform: &UiGlobalTransform,
) -> Option<Ray3d> {
    let scale = node.inverse_scale_factor();
    if scale <= 0.0 {
        return None;
    }
    let size = node.size();
    let local = pointer / scale - (transform.translation - size * 0.5);
    if local.cmplt(Vec2::ZERO).any() || local.cmpgt(size).any() {
        return None;
    }
    camera.viewport_to_world(camera_pose, local).ok()
}

/// Where `ray` enters the block at `pose` with `half_extents`, in the scene's
/// ship-local space. A block is its section's full collider box at its local
/// pose, the box its outline draws. A ray that starts inside the box enters it
/// where it starts.
fn enter_block(ray: Ray3d, pose: Transform, half_extents: Vec3) -> Option<Vec3> {
    let to_local = pose.compute_affine().inverse();
    let origin = to_local.transform_point3(ray.origin);
    let direction = Dir3::new(to_local.transform_vector3(*ray.direction)).ok()?;
    let half = half_extents.max(Vec3::splat(0.1));
    let distance = RayCast3d::new(origin, direction, f32::MAX)
        .aabb_intersection_at(&Aabb3d::new(Vec3::ZERO, half))?;
    Some(pose.transform_point(origin + *direction * distance))
}

/// The block `ray` enters first among `views`, and where it enters it, in
/// the scene's ship-local space.
pub(crate) fn pick_hull_block(ray: Ray3d, views: &[HullSectionView]) -> Option<(Entity, Vec3)> {
    views
        .iter()
        .filter_map(|view| {
            let hit = enter_block(ray, view.local, view.half_extents)?;
            Some((view.entity, hit, ray.origin.distance_squared(hit)))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(entity, hit, _)| (entity, hit))
}

/// How far off its face a socket's outward lane starts, in engine units, so
/// the lane does not count the face it leaves. A section that touches the
/// face still blocks it: the lane starts inside that section's box.
const LANE_START: f32 = 1e-3;

/// The sockets of design section `index`, whose block is `own`, that the
/// ghost may aim `offered` at; the pointer takes the one nearest its hit
/// ([`nearest_link_point`]). Empty when the section has none, and the ghost
/// shows nothing there.
///
/// A target is a free socket ([`free_link_points`]) whose outward lane
/// leaves the ship without entering another block in `views`, where the
/// part stands clear as drawn ([`section_add_clear`] at the default
/// [`MountPose`]), so a roll or socket step never moves the ghost to
/// another point: the fit at the chosen pose gives the verdict. A section
/// inside the hull has no open lane, and a socket a part covers fails the
/// clear check, so neither is ever a target. A part with no socket keeps
/// every open point, so the ghost still shows its refusal.
pub(crate) fn ghost_targets(
    design: &[RefitPlacedSection<'_>],
    index: usize,
    own: Entity,
    views: &[HullSectionView],
    offered: &SectionConfig,
) -> Vec<usize> {
    let target = &design[index];
    let sockets = &target.config.base.link_points;
    free_link_points(design, index)
        .into_iter()
        .filter(|&point| {
            let (anchor, normal) =
                link_point_pose(target.position, target.rotation, &sockets[point]);
            socket_lane_open(anchor, normal, own, views)
        })
        .filter(|&point| {
            !matches!(
                section_add_clear(design, index, point, offered, MountPose::default()),
                Err(SectionAddFaultType::Occupied | SectionAddFaultType::Overlap)
            )
        })
        .collect()
}

/// Whether the outward lane of a socket at `anchor` facing `normal`, both
/// in ship-local space, leaves the ship without entering a block in `views`
/// other than `own`, the block of the section that carries the socket. A
/// free socket with a closed lane is inside the hull, and the ghost never
/// aims there ([`ghost_targets`]).
pub fn socket_lane_open(
    anchor: Vec3,
    normal: Vec3,
    own: Entity,
    views: &[HullSectionView],
) -> bool {
    let Ok(direction) = Dir3::new(normal) else {
        return false;
    };
    let lane = Ray3d::new(anchor + *direction * LANE_START, direction);
    views
        .iter()
        .filter(|view| view.entity != own)
        .all(|view| enter_block(lane, view.local, view.half_extents).is_none())
}

/// Solve the block under the pointer and, with a part in hand, where a click
/// would add it and whether it may.
#[expect(
    clippy::too_many_arguments,
    reason = "one solve reading the view, the catalogue, both holds and the bindings"
)]
pub(crate) fn update_hull_placement(
    runtime: Res<HullRuntime>,
    held: Res<HeldPart>,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    sections: Option<Res<GameSections>>,
    site: StationSite,
    views: HullSections,
    q_holds: Query<(&ShipInventory, &ShipCredits)>,
    q_storage: Query<&StationStorage, With<StationMarker>>,
    q_bindings: Query<SectionBindingRow, With<SectionMarker>>,
    q_camera: Query<(&Camera, &GlobalTransform), With<HullCameraMarker>>,
    q_viewport: Query<(&ComputedNode, &UiGlobalTransform), With<HullViewportMarker>>,
    q_lost: Query<&HullLostBlock>,
    mut preview: ResMut<HullPlacementPreview>,
    mut cache: Local<GhostFitCache>,
) {
    let mut hovered = None;
    let mut placement = None;
    let blocks: Vec<HullSectionView> = if runtime.active {
        views.collect()
    } else {
        Vec::new()
    };
    let ray = (|| {
        let pointer = runtime.pointer?;
        let (camera, camera_pose) = q_camera.single().ok()?;
        let (node, transform) = q_viewport.single().ok()?;
        // The camera re-derives its target size in `PostUpdate`; until it has
        // the view's size it unprojects into the old one.
        if camera.physical_target_size() != Some(node.size().round().as_uvec2()) {
            return None;
        }
        view_ray(pointer, camera, camera_pose, node, transform)
    })();
    let mut hit = ray.and_then(|ray| pick_hull_block(ray, &blocks));
    // With no part in hand a lost block in front takes the pointer. A held
    // part aims at live blocks only.
    let mut hovered_lost = None;
    if let (Some(ray), None) = (ray, &held.0) {
        let live = hit.map_or(f32::INFINITY, |(_, at)| ray.origin.distance_squared(at));
        hovered_lost = q_lost
            .iter()
            .filter_map(|lost| {
                let at = enter_block(ray, lost.local, lost.half_extents)?;
                Some((ray.origin.distance_squared(at), &lost.section))
            })
            .filter(|(distance, _)| *distance < live)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, section)| section.clone());
        if hovered_lost.is_some() {
            hit = None;
        }
    }
    if let Some((entity, hit)) = hit {
        hovered = Some(entity);
        let resolved = if site.gate(StationSiteType::Refit) {
            site.resolve(StationSiteType::Refit)
        } else {
            None
        };
        if let (Some(prototype), Some(resolved), Some(items), Some(sections), Some(recipes)) =
            (held.0.as_ref(), resolved, items, sections, recipes)
        {
            let offered = sections.get_section(prototype).unwrap_or_else(|| {
                panic!("place: the section catalogue has no part '{prototype}'")
            });
            if let Some(section) = resolved.selected_section(Some(entity)) {
                let (placed, live) = resolved.refit_design();
                let index = resolved.design_index(section);
                // The targets read the whole design and every block, so they
                // are kept while the section, the design and the part stay.
                let mut hasher = DefaultHasher::new();
                resolved.fit_key(section, usize::MAX).hash(&mut hasher);
                prototype.hash(&mut hasher);
                let targets_key = hasher.finish();
                if cache.targets_key != Some(targets_key) {
                    cache.targets = ghost_targets(&placed, index, entity, &blocks, offered);
                    cache.targets_key = Some(targets_key);
                }
                let target = &placed[index];
                let sockets = &target.config.base.link_points;
                let free = nearest_link_point(
                    target.position,
                    target.rotation,
                    sockets,
                    cache.targets.iter().copied(),
                    hit,
                );
                if let Some(free) = free {
                    let partner = resolved.site_stock(|site| {
                        q_holds
                            .get(site)
                            .ok()
                            .map(|(stock, credits)| (stock, credits.0))
                    });
                    let (anchor, normal) =
                        link_point_pose(target.position, target.rotation, &sockets[free]);
                    let mount = runtime.mount;
                    let pose = section_add_pose(&placed, index, free, offered, mount)
                        .ok()
                        .map(|(position, rotation)| {
                            Transform::from_translation(position).with_rotation(rotation)
                        });
                    let mut hasher = DefaultHasher::new();
                    resolved.fit_key(section, free).hash(&mut hasher);
                    prototype.hash(&mut hasher);
                    mount.hash(&mut hasher);
                    let key = hasher.finish();
                    if cache.key != Some(key) {
                        // The docked station counts too: a part that would
                        // sink into it is refused at the ghost.
                        let outside = site.partner_colliders(&resolved);
                        cache.fit = Some(section_add_fit(
                            &placed,
                            &live,
                            index,
                            free,
                            offered,
                            mount,
                            &outside,
                            &largest_visitor(),
                        ));
                        cache.key = Some(key);
                    }
                    let fit = cache.fit.clone().expect("the cache holds the keyed fit");
                    let (own, own_cr) = q_holds
                        .get(resolved.player)
                        .expect("the player ship carries a ShipInventory and ShipCredits");
                    let bound = live_bindings(&resolved, &q_bindings);
                    let (verdict, payment) = match resolved.plan_add(
                        &items,
                        &recipes,
                        offered,
                        fit,
                        &bound,
                        own,
                        own_cr.0,
                        partner,
                        resolved.partner.and_then(|(at, ..)| q_storage.get(at).ok()),
                    ) {
                        Ok(plan) => (Ok(cr_text(plan.payment.price_cr)), Some(plan.payment)),
                        Err(refusal) => (Err(add_refusal_tag(&refusal)), None),
                    };
                    placement = Some(HullPlacement {
                        section: section.id.clone(),
                        point: sockets[free].id.clone(),
                        prototype: prototype.clone(),
                        mount,
                        pose,
                        anchor,
                        normal,
                        verdict,
                        payment,
                    });
                }
            }
        }
    }
    if preview.hovered != hovered {
        preview.hovered = hovered;
    }
    if preview.hovered_lost != hovered_lost {
        preview.hovered_lost = hovered_lost;
    }
    if preview.placement != placement {
        preview.placement = placement;
    }
}

/// Turn a new part in hand to its default [`MountPose`]: the part as drawn,
/// on its first socket. The gallery's Place, the pick key and a close all
/// change the part in hand.
pub(crate) fn reset_mount_for_new_part(held: Res<HeldPart>, mut runtime: ResMut<HullRuntime>) {
    if held.is_changed() && runtime.mount != MountPose::default() {
        runtime.mount = MountPose::default();
    }
}

/// Put the part the section under the pointer was built from in hand on
/// `hull_pick` (Q), as the editor's pipette does, at the default
/// [`MountPose`]. Only at a Refit station, for a part the player may fit
/// there ([`SectionFitting::allows`]); else it buzzes. Over no section it
/// puts the part in hand away. Read off the desk only: the pad has no pointer, and its half
/// of the key turns the view.
#[expect(
    clippy::too_many_arguments,
    reason = "one key read against the pane, the hovered block and the site"
)]
pub(crate) fn pick_hull_part(
    pause: Res<State<PauseStates>>,
    pane: Res<InterfacePaneType>,
    bindings: Res<InputBindings>,
    sources: InputSources,
    preview: Res<HullPlacementPreview>,
    site: StationSite,
    runtime: Res<HullRuntime>,
    mut held: ResMut<HeldPart>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if *pause.get() != PauseStates::Interface
        || *pane != InterfacePaneType::Hull
        || runtime.rebind_armed()
        || !bindings
            .get("hull_pick")
            .is_some_and(|action| sources.just_pressed_desk(action))
    {
        return;
    }
    // Q over no section puts the part in hand away: an empty hand, no ghost.
    let Some(hovered) = preview.hovered else {
        if held.0.is_some() {
            held.0 = None;
        }
        return;
    };
    let resolved = if site.gate(StationSiteType::Refit) {
        site.resolve(StationSiteType::Refit)
    } else {
        None
    };
    let Some(resolved) = resolved else {
        play_menu_deny(&mut commands, bank.as_deref());
        return;
    };
    let Some(section) = resolved.selected_section(Some(hovered)) else {
        return;
    };
    let part = &section.config.base;
    let allowed = resolved
        .fitting
        .as_deref()
        .expect("a site past the Refit gate has a fitting")
        .allows(&part.id)
        .is_ok();
    if part.hide_in_editor || !allowed {
        play_menu_deny(&mut commands, bank.as_deref());
        return;
    }
    if held.id() != Some(part.id.as_str()) {
        held.0 = Some(part.id.clone());
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// The target face plate's thickness, in scene units (one unit is one cell).
const TARGET_FACE_DEPTH: f32 = 0.04;

/// While a part is held, draw the block under the pointer opaque, so the
/// faces behind it do not show through, and put an opaque plate on the face
/// the part mounts on: the face whose outward axis is nearest the target
/// socket's normal. A block a delete of the selection would cut off the dock
/// ([`HullRuntime::delete_severed`]) wears the translucent Danger fill. Every
/// other block wears its health tone's fill. This system is the block fill's
/// only writer after the spawn, so a block goes back to its tone fill the frame
/// the part is put down or the verdict clears.
pub(crate) fn sync_hull_target_face(
    runtime: Res<HullRuntime>,
    held: Res<HeldPart>,
    preview: Res<HullPlacementPreview>,
    mut q_block: Query<
        (
            &HullBlock,
            &Transform,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<HullTargetFace>,
    >,
    mut q_face: Query<(&mut Transform, &mut Visibility), With<HullTargetFace>>,
) {
    if !runtime.active {
        return;
    }
    let target = held.0.as_ref().and(preview.hovered);
    let severed = runtime.delete_severed();
    let mut plate = None;
    for (block, pose, mut material) in &mut q_block {
        let aimed = target == Some(block.section);
        let want = if aimed {
            runtime
                .mat_tones_solid
                .iter()
                .find(|(tone, _)| *tone == block.tone)
                .map(|(_, material)| material)
        } else if severed.contains(&block.section) {
            runtime.mat_fill_severed.as_ref()
        } else {
            let alpha = block_fill_alpha(block.family, block.tone);
            runtime.tone_fill(block.tone, alpha)
        };
        if let Some(want) = want {
            if material.0 != *want {
                material.0 = want.clone();
            }
        }
        if let (true, Some(placement)) = (aimed, preview.placement.as_ref()) {
            plate = Some(target_face_pose(*pose, block.full, placement.normal));
        }
    }
    let Some(face) = runtime.target_face else {
        return;
    };
    let Ok((mut pose, mut visibility)) = q_face.get_mut(face) else {
        return;
    };
    let shown = if plate.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if *visibility != shown {
        *visibility = shown;
    }
    if let Some(plate) = plate {
        if *pose != plate {
            *pose = plate;
        }
    }
}

/// The plate on the face of a block at `block` with full size `full` whose
/// outward axis is nearest `normal` (ship-local): flush on the fill, the
/// fill's width and height, [`TARGET_FACE_DEPTH`] deep.
pub(crate) fn target_face_pose(block: Transform, full: Vec3, normal: Vec3) -> Transform {
    let local = block.rotation.inverse() * normal;
    let axis = local.abs().max_position();
    let fill = full * HULL_BLOCK_FILL_SCALE;
    let mut offset = Vec3::ZERO;
    offset[axis] = local[axis].signum() * (fill[axis] + TARGET_FACE_DEPTH) * 0.5;
    let mut scale = fill;
    scale[axis] = TARGET_FACE_DEPTH;
    Transform {
        translation: block.translation + block.rotation * offset,
        rotation: block.rotation,
        scale,
    }
}

/// Draw the solved placement: the part's block at its pose with a valid or
/// refused outline, and the callout with its price or refusal beside it.
#[expect(
    clippy::too_many_arguments,
    reason = "the ghost reconciles a block, its outline and a callout from one solve"
)]
pub(crate) fn sync_hull_ghost(
    mut commands: Commands,
    runtime: Res<HullRuntime>,
    preview: Res<HullPlacementPreview>,
    sections: Option<Res<GameSections>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mut q_ghost: Query<(Entity, &HullGhostBlock, &mut Transform)>,
    mut q_outline: Query<(&ChildOf, &mut MeshMaterial3d<StandardMaterial>), With<HullGhostOutline>>,
    q_camera: Query<(&Camera, &GlobalTransform), With<HullCameraMarker>>,
    q_viewport: Query<(Entity, &ComputedNode), With<HullViewportMarker>>,
    mut q_callout: Query<(&mut Node, &mut Visibility, &Children), With<HullGhostCallout>>,
    mut q_text: Query<(&mut Text, &mut ThemedText)>,
) {
    let placement = preview.placement.as_ref();
    let wanted = placement.and_then(|placement| {
        placement.pose.map(|pose| {
            (
                placement.prototype.as_str(),
                pose,
                placement.verdict.is_ok(),
            )
        })
    });
    let outline = |valid: bool| {
        if valid {
            runtime.mat_ghost_go.clone()
        } else {
            runtime.mat_ghost_no.clone()
        }
    };

    let mut kept = false;
    for (entity, ghost, mut transform) in &mut q_ghost {
        match wanted {
            Some((prototype, pose, valid)) if ghost.prototype == prototype && !kept => {
                if *transform != pose {
                    *transform = pose;
                }
                if let Some(material) = outline(valid) {
                    for (owner, mut current) in &mut q_outline {
                        if owner.parent() == entity && current.0 != material {
                            current.0 = material.clone();
                        }
                    }
                }
                kept = true;
            }
            _ => commands.entity(entity).despawn(),
        }
    }
    if let (false, Some((prototype, pose, valid)), Some(sections), Some(mut meshes), Some(root)) =
        (kept, wanted, sections, meshes, runtime.scene_root)
    {
        if let Some(offered) = sections.get_section(prototype) {
            let full = (offered
                .base
                .collider
                .unwrap_or_default()
                .aabb_half_extents()
                * 2.0)
                .max(Vec3::splat(0.2));
            let fill = full * HULL_BLOCK_FILL_SCALE;
            let mut ghost = commands.spawn((
                HullGhostBlock {
                    prototype: prototype.to_string(),
                },
                Name::new("HullGhost"),
                Mesh3d(meshes.add(Cuboid::new(fill.x, fill.y, fill.z))),
                pose,
                RenderLayers::layer(HULL_LAYER),
                ChildOf(root),
            ));
            if let Some(material) = runtime
                .mat_blocks
                .get(SectionIconType::of(offered.kind.class()) as usize)
            {
                ghost.insert(MeshMaterial3d(material.clone()));
            }
            if let (Some(edges), Some(material)) = (&runtime.edge_mesh, outline(valid)) {
                ghost.with_children(|ghost| {
                    ghost.spawn((
                        HullGhostOutline,
                        Mesh3d(edges.clone()),
                        MeshMaterial3d(material),
                        Transform::from_scale(full),
                        RenderLayers::layer(HULL_LAYER),
                    ));
                });
            }
        }
    }

    let Ok((viewport, node)) = q_viewport.single() else {
        return;
    };
    let Ok((mut callout, mut visibility, children)) = q_callout.single_mut() else {
        commands.spawn((
            HullGhostCallout,
            Name::new(HULL_GHOST_CALLOUT),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::axes(Val::Px(metrics::GAP), Val::Px(metrics::GAP_S)),
                max_width: Val::Px(360.0),
                ..default()
            },
            BackgroundColor(Color::NONE),
            ThemedFill::alpha(UiColorType::Background, 0.85),
            ThemedRadius::control(),
            Visibility::Hidden,
            Pickable::IGNORE,
            // Above the section badges, its siblings, which would cover its
            // text on a dense hull.
            ZIndex(1),
            ChildOf(viewport),
            children![(text("", TextRole::Body), Pickable::IGNORE)],
        ));
        return;
    };
    let projected =
        placement
            .zip(q_camera.single().ok())
            .and_then(|(placement, (camera, camera_pose))| {
                let point = placement
                    .pose
                    .map_or(placement.anchor, |pose| pose.translation);
                let to_logical = node.inverse_scale_factor();
                camera
                    .world_to_viewport(camera_pose, point)
                    .ok()
                    .map(|p| (placement, p * to_logical))
            });
    let Some((placement, at)) = projected else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    let left = Val::Px(at.x + CALLOUT_OFFSET_PX.x);
    let top = Val::Px(at.y + CALLOUT_OFFSET_PX.y);
    if callout.left != left || callout.top != top {
        callout.left = left;
        callout.top = top;
    }
    visibility.set_if_neq(Visibility::Inherited);
    let (line, color) = match &placement.verdict {
        Ok(line) => (line, UiColorType::Nominal),
        Err(line) => (line, UiColorType::Danger),
    };
    for child in children.iter() {
        if let Ok((mut text, mut themed)) = q_text.get_mut(child) {
            if text.0 != *line {
                text.0 = line.clone();
            }
            if themed.color != color {
                themed.color = color;
            }
        }
    }
}

/// Where ship-local point `point` shows in the window, in logical pixels,
/// while the Hull pane draws its view: the pixel a driven run points at to
/// aim the ghost there. `None` when the view or its camera is not up yet or
/// the point is behind the camera.
pub fn hull_view_window_px(world: &World, point: Vec3) -> Option<Vec2> {
    let mut cameras =
        world.try_query_filtered::<(&Camera, &GlobalTransform), With<HullCameraMarker>>()?;
    let (camera, camera_pose) = cameras.single(world).ok()?;
    let mut viewports = world
        .try_query_filtered::<(&ComputedNode, &UiGlobalTransform), With<HullViewportMarker>>()?;
    let (node, transform) = viewports.single(world).ok()?;
    let local = camera.world_to_viewport(camera_pose, point).ok()?;
    let min = transform.translation - node.size() * 0.5;
    Some((min + local) * node.inverse_scale_factor())
}

/// The placement the ghost shows this frame, while a part in hand is aimed
/// over the view: what a diagnostics overlay draws and prints.
pub fn hull_placement(world: &World) -> Option<&HullPlacement> {
    world
        .get_resource::<HullPlacementPreview>()?
        .placement
        .as_ref()
}

/// The section block under the pointer this frame, while the pointer is over
/// the view: what `hull_pick` takes the part of.
pub fn hull_hovered_section(world: &World) -> Option<Entity> {
    world.get_resource::<HullPlacementPreview>()?.hovered
}

/// The design section id and socket id the ghost is aimed at, and whether a
/// click there would add, while a part is in hand over the view: what a
/// driven run checks before it clicks. `None` while no placement is aimed.
pub fn hull_ghost_aim(world: &World) -> Option<(String, String, bool)> {
    let placement = world
        .get_resource::<HullPlacementPreview>()?
        .placement
        .as_ref()?;
    Some((
        placement.section.clone(),
        placement.point.clone(),
        placement.verdict.is_ok(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(entity: Entity, at: Vec3, half: Vec3) -> HullSectionView {
        HullSectionView {
            repair_rule: ("base/HullPlate".into(), 20.0, 4.0),
            entity,
            code: String::new(),
            kind: SectionClass::Hull,
            name: String::new(),
            local: Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            half_extents: half,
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

    #[test]
    fn a_ray_picks_the_nearest_block_it_enters_on_its_rotated_box() {
        let near = Entity::from_raw_u32(1).expect("a valid index");
        let far = Entity::from_raw_u32(2).expect("a valid index");
        // A long box turned a quarter about Y: 4 long on X in its own frame,
        // so 4 deep on Z and 1 wide on X in the scene.
        let views = [
            block(far, Vec3::new(10.0, 0.0, 0.0), Vec3::new(4.0, 1.0, 1.0)),
            block(near, Vec3::ZERO, Vec3::new(4.0, 1.0, 1.0)),
        ];
        let along_x = Ray3d::new(Vec3::new(-20.0, 0.0, 0.0), Dir3::X);
        let (entity, hit) = pick_hull_block(along_x, &views).expect("the ray enters a block");
        assert_eq!(entity, near);
        assert!(hit.distance(Vec3::new(-1.0, 0.0, 0.0)) < 1e-4, "hit {hit}");

        let past_the_turned_box = Ray3d::new(Vec3::new(-20.0, 0.0, 3.0), Dir3::X);
        let (entity, hit) =
            pick_hull_block(past_the_turned_box, &views).expect("the ray enters a block");
        assert_eq!(entity, near, "the turned box reaches 4 along Z");
        assert!(hit.distance(Vec3::new(-1.0, 0.0, 3.0)) < 1e-4, "hit {hit}");

        let wide = Ray3d::new(Vec3::new(-20.0, 0.0, 6.0), Dir3::X);
        assert!(pick_hull_block(wide, &views).is_none());
    }

    fn cube_view(entity: Entity, at: Vec3, half: Vec3) -> HullSectionView {
        HullSectionView {
            repair_rule: ("base/HullPlate".into(), 20.0, 4.0),
            local: Transform::from_translation(at),
            ..block(entity, at, half)
        }
    }

    fn part(id: &str, size: Vec3, link_points: Vec<LinkPoint>) -> SectionConfig {
        SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                collider: Some(SectionCollider::Cuboid { size }),
                link_points,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        }
    }

    /// A cube closed in by five cubes and, on +X, a socketless tank smaller
    /// than a cell: a ray past the tank enters the inner cube, whose one free
    /// socket opens into the tank, so the ghost aims nowhere. A ray onto an
    /// outer cube aims at that cube's open face.
    #[test]
    fn a_ray_through_an_interior_section_never_aims_the_ghost_at_it() {
        let cube = part("cube", Vec3::ONE, unit_cube_link_points());
        let tank = part("tank", Vec3::splat(0.6), Vec::new());
        let at = [
            Vec3::ZERO,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
            Vec3::X,
        ];
        let design: Vec<RefitPlacedSection<'_>> = at
            .iter()
            .enumerate()
            .map(|(index, &position)| RefitPlacedSection {
                position,
                rotation: Quat::IDENTITY,
                config: if index == 6 { &tank } else { &cube },
                working: true,
            })
            .collect();
        let entity = |index: usize| Entity::from_raw_u32(index as u32 + 1).expect("a valid index");
        let views: Vec<HullSectionView> = design
            .iter()
            .enumerate()
            .map(|(index, section)| {
                let half = if index == 6 { 0.3 } else { 0.5 };
                cube_view(entity(index), section.position, Vec3::splat(half))
            })
            .collect();

        let past_the_tank = Ray3d::new(Vec3::new(5.0, 0.4, 0.0), Dir3::NEG_X);
        let (inner, _) = pick_hull_block(past_the_tank, &views).expect("the ray enters a block");
        assert_eq!(inner, entity(0), "the ray slips past the tank");
        assert_eq!(free_link_points(&design, 0).len(), 1, "only +X is free");
        assert!(
            ghost_targets(&design, 0, inner, &views, &cube).is_empty(),
            "the inner cube is never a target"
        );

        let onto_the_top = Ray3d::new(Vec3::new(0.0, 5.0, 0.0), Dir3::NEG_Y);
        let (top, hit_top) = pick_hull_block(onto_the_top, &views).expect("the ray enters a block");
        assert_eq!(top, entity(2));
        let targets = ghost_targets(&design, 2, top, &views, &cube);
        let aimed = nearest_link_point(
            Vec3::Y,
            Quat::IDENTITY,
            &cube.base.link_points,
            targets,
            hit_top,
        )
        .expect("the top cube's open face is a target");
        assert_eq!(cube.base.link_points[aimed].id, "positive_y");
    }
}
