//! The ship's 3D view: the block model built from the live section tree, its
//! camera and orbit controls, and the badges and outlines drawn over it; plus
//! the observers of the view and panel buttons.
//!
//! Blocks are placed in the ship's LOCAL space so the view is identical
//! wherever the ship is in the world.
//!
//! Touch this module when changing how the ship is drawn or selected in.

use std::collections::{BTreeMap, BTreeSet};

use bevy::{
    asset::RenderAssetUsages,
    camera::{visibility::RenderLayers, ImageRenderTarget, RenderTarget},
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    ui_widgets::{Activate, Button},
};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::{
    derive_link_point_graph, GalleryCategory, GameSections, HeldPart, MountPose,
    PlacedSectionCollider, PlacedSectionLinkPoints, ShipDesignSections, ShipRepairJobs,
};
use nova_sound::prelude::*;
use nova_ui::{
    input_mode::prelude::InputMode,
    prelude::{text, AmountChanged, TextRole, VerbGate},
    theme::{ActiveUiTheme, UiColorType},
    widget::{ButtonCueType, ThemedBorder, ThemedFill, ThemedImageTint, ThemedRadius},
};

use super::{
    delete::SectionDeleteRefusal,
    ghost::{commit_placement, HullPlacementPreview},
    refit::SectionAddCommand,
    sections::*,
    *,
};
use crate::{
    icons::{icon_node, InterfaceIcons, SectionIconType},
    pane::{interface_shown, view_label_pad, InterfacePaneType},
    terminal::{NovaOsAppInput, NovaOsCloseTransition},
    viewer::{cycle_index, orbit_eye, solid, unlit, zoom_radius, OrbitGesture},
};

#[derive(Component)]
pub(crate) struct HullViewportMarker;
/// The section-panel container.
#[derive(Component)]
pub(crate) struct HullPanelMarker;
/// Which live part of the panel a node is, so one system refreshes them all.
/// On a text node the field is the text it shows; on a node without text it
/// is the part that holds that text, shown only while the selection has it.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HullPanelField {
    /// The section's input binding.
    Control,
    /// The Repair block, shown only while the selection has repairable damage.
    RepairForm,
    /// The Rebuild block, shown while a lost section is picked.
    Rebuild,
    /// The banner over the view while a rebind is armed. The banner row and
    /// its text both carry it: the row is shown or hidden, the text is set.
    RebindPrompt,
    /// The Remove block, shown while Delete works at this dock or while a
    /// lost section is picked.
    Salvage,
}

/// The key chip on the rebind banner that only a thruster's capture takes:
/// Backspace puts a thruster back on the Main Drive.
#[derive(Component)]
pub(crate) struct HullRebindDriveKey;

/// A tag on the rebind banner, shown while the last source the capture took
/// was refused for this word.
#[derive(Component)]
pub(crate) struct HullRebindRefusal(pub(crate) &'static str);

/// The rebind refusal of a source another action already holds.
pub(crate) const REBIND_IN_USE: &str = "IN USE";
/// The rebind refusal of the pointer's own button.
pub(crate) const REBIND_RESERVED: &str = "RESERVED";
/// The repair draft's amount row: whole plates, up to what the hold and the
/// missing integrity allow.
#[derive(Component)]
pub(crate) struct HullRepairQuantity;
/// The status dot in a section badge's corner.
#[derive(Component)]
pub(crate) struct HullStatusPip;
/// Which action a panel button raises, so `update_hull_panel` can disable it.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HullPanelButton {
    Repair,
    Rebind,
    Delete,
}
#[derive(Component)]
pub(crate) struct HullCameraMarker;
#[derive(Component)]
pub(crate) struct HullSceneRoot;
/// Default-off structural edge overlay derived from live section sockets.
#[derive(Component)]
pub(crate) struct HullMateOverlay;

/// A schematic block for one section, filled in its health tone; the badge
/// carries the family icon.
#[derive(Component)]
pub(crate) struct HullBlock {
    pub(crate) section: Entity,
    /// The section's family, which with the tone picks how translucent its
    /// fill is ([`block_fill_alpha`]).
    pub(crate) family: SectionIconType,
    /// The section's [`HullSectionView::block_color`], which colours the
    /// fill; `project_hull_blips` keeps it current.
    pub(crate) tone: UiColorType,
    /// The section's full collider size; the fill is this times
    /// [`HULL_BLOCK_FILL_SCALE`].
    pub(crate) full: Vec3,
}

/// The translucent dark block of a lost section: a design section of the
/// player ship with no live section of its id. Its [`HullBlockOutline`] is
/// dashed; while the section is picked it is solid and takes the accent.
#[derive(Component)]
pub(crate) struct HullLostBlock {
    /// The design section id, as [`HullRuntime::selected_lost`] holds it.
    pub(crate) section: String,
    /// The code the section had and its rebuild gets back.
    pub(crate) code: String,
    pub(crate) family: SectionIconType,
    /// The design pose in the ship's local space.
    pub(crate) local: Transform,
    /// Half the design collider's size, in engine units.
    pub(crate) half_extents: Vec3,
}

/// The opaque plate on the face of the hovered block that the held part
/// mounts on. One per scene, hidden while no part is aimed.
#[derive(Component)]
pub(crate) struct HullTargetFace;

/// The bright box outline riding on a [`HullBlock`] or a [`HullLostBlock`] (a
/// `LineList` of the cuboid's 12 edges) - the separation cue that keeps adjacent
/// sections from merging. Its material switches to the accent while its section
/// is selected; the section identity lives on the parent block, which the
/// outline derives via [`ChildOf`].
#[derive(Component)]
pub(crate) struct HullBlockOutline;

/// A projected, clickable section badge over the viewport: the family icon on
/// a dark tile, a status pip in its corner and a code label, named by
/// [`section_badge_name`]. HP and ammo live in the section panel.
#[derive(Component)]
pub(crate) struct HullBlip {
    pub(crate) section: Entity,
}

/// The badge of a lost section over its [`HullLostBlock`]: the badge of a
/// [`HullBlip`] with a neutralized section's dark pip and muted icon.
#[derive(Component)]
pub(crate) struct HullLostBlip {
    /// The design section id.
    pub(crate) section: String,
}

/// A badge's code label. Shown only for the selected section: a carrier has
/// two thousand of these, and two thousand labels is a wall, not a label layer.
#[derive(Component)]
pub(crate) struct HullBlipLabel;

/// The ship camera's orbit state (own spherical math, like `MapOrbit`, because
/// the shared smoothed orbit does not drive an RTT camera -
/// `verify-reused-driver-actually-moves`).
#[derive(Component, Clone)]
pub(crate) struct HullOrbit {
    pub(crate) theta: f32,
    pub(crate) phi: f32,
    pub(crate) radius: f32,
    /// The eased orbit center the camera currently looks at and orbits around.
    pub(crate) center: Vec3,
    /// Where `center` is easing toward - the selected section's local position,
    /// or `center_home` after a `viewer_reframe`.
    pub(crate) center_target: Vec3,
    /// The whole-ship centroid; `viewer_reframe` re-frames the ship by
    /// retargeting here.
    pub(crate) center_home: Vec3,
    /// The pick `center_target` was last set for. The center only retargets
    /// when [`HullRuntime::pick`] diverges from this, so the home reframe is
    /// not immediately chased back to the still-picked section.
    pub(crate) centered_on: Option<HullPickType>,
}

/// A section the Hull view can pick: a live section, or a lost section by
/// its design section id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HullPickType {
    /// A live section entity, as [`HullRuntime::selected`] holds it.
    Live(Entity),
    /// A lost design section id, as [`HullRuntime::selected_lost`] holds it.
    Lost(String),
}

/// Live state of the Hull pane.
#[derive(Resource, Default)]
pub struct HullRuntime {
    pub(crate) active: bool,
    pub(crate) image: Option<Handle<Image>>,
    pub(crate) scene_root: Option<Entity>,
    pub(crate) blips: bevy::platform::collections::HashMap<Entity, Entity>,
    /// The schematic block per section, kept in step with the live section
    /// tree by `manage_hull_scene` while the pane is open.
    pub(crate) blocks: bevy::platform::collections::HashMap<Entity, Entity>,
    /// The structural mate overlay, rebuilt when the section tree changes.
    pub(crate) mate_overlay: Option<Entity>,
    /// The [`HullLostBlock`]s, rebuilt when the section tree changes.
    pub(crate) lost_blocks: Vec<Entity>,
    /// The badge of each lost block, keyed by the block.
    pub(crate) lost_blips: bevy::platform::collections::HashMap<Entity, Entity>,
    /// The translucent dark fill of every lost block.
    pub(crate) mat_lost: Option<Handle<StandardMaterial>>,
    /// The translucent fill per section family, worn by the held part's ghost.
    pub(crate) mat_blocks: Vec<Handle<StandardMaterial>>,
    /// The translucent block fill per status tone and fill alpha, shared by
    /// every block. [`paint_hull_materials`] makes it and every other material
    /// here.
    pub(crate) mat_tones: Vec<(UiColorType, f32, Handle<StandardMaterial>)>,
    /// The opaque fill per status tone, worn by the block a held part aims at
    /// so the faces behind it do not show through.
    pub(crate) mat_tones_solid: Vec<(UiColorType, Handle<StandardMaterial>)>,
    /// The target face plate and its material.
    pub(crate) target_face: Option<Entity>,
    pub(crate) mat_target_face: Option<Handle<StandardMaterial>>,
    pub(crate) mat_mates: Option<Handle<StandardMaterial>>,
    /// The bow arrow's fill.
    pub(crate) mat_bow: Option<Handle<StandardMaterial>>,
    pub(crate) edge_mesh: Option<Handle<Mesh>>,
    /// The box outline, and its accent variant for the selected section;
    /// swapped per block in `update_hull_blocks`.
    pub(crate) mat_outline: Option<Handle<StandardMaterial>>,
    pub(crate) mat_outline_selected: Option<Handle<StandardMaterial>>,
    pub(crate) selected: Option<Entity>,
    /// Why the armed rebind refused the last source it captured, as the
    /// banner's one tag word; cleared when the capture ends.
    pub(crate) rebind_refused: Option<&'static str>,
    /// Why the last SOS call found no answer, as Call SOS's tag word;
    /// cleared when the Distress block stops offering a call.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) rescue_refused: Option<&'static str>,
    /// What the Distress block last drew; `None` while it hides.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) rescue: Option<super::rescue::RescueView>,
    /// Whether Repair is valid for the current selection, cached by
    /// `update_hull_panel` so the button `Activate` observer can no-op on a
    /// disabled action without re-deriving the section's validity.
    pub(crate) panel_repair_enabled: bool,
    pub(crate) panel_rebind_enabled: bool,
    /// Whether the selection has repairable damage, so the repair form and
    /// the repair key apply. Cached by `update_hull_panel` for the footer.
    pub(crate) panel_repairable: bool,
    /// Whether the ship is docked at a living station that refits, so the
    /// Catalogue view opens and a picked part can be placed. Cached by
    /// `update_hull_view` for the switch and the key hints.
    pub(crate) refits: bool,
    /// Whether the selection can be deleted now, cached by
    /// `update_hull_delete_verdict`: `None` while there is no selection,
    /// else the parts a delete gives back or the refusal, which carries its
    /// gate, its cause, the same parts and the sections a split would cut off
    /// the dock.
    pub(crate) delete_verdict: Option<Result<BTreeMap<ItemDesignId, u32>, SectionDeleteRefusal>>,
    /// Draft quantity belongs to this section; changing selection starts at Max.
    /// A full section, or any section before the player ship's inventory
    /// exists, does not take the draft, so damage or arriving stock starts it
    /// at Max instead of the 0 snapshot taken before.
    pub(crate) repair_target: Option<Entity>,
    /// The repair draft in whole plates; `None` with no selection.
    pub(crate) requested_plates: Option<u32>,
    /// Section waiting for a replacement keyboard or mouse binding.
    pub(crate) rebinding: Option<Entity>,
    /// Holds the capture until every button is up, so the key or click that
    /// ARMED it is not the one captured.
    pub(crate) rebind_awaiting_release: bool,
    /// Set when a capture binds or cancels, cleared once every button is up:
    /// the captured key is still held, and it must not also turn the view.
    pub(crate) rebind_swallow: bool,
    /// Whether the structural mate overlay is visible.
    pub(crate) show_mates: bool,
    /// The design section id an add placed, selected once its entity is live.
    pub(crate) reselect: Option<String>,
    /// How the part in hand ([`HeldPart`]) mates its socket, stepped by
    /// `hull_part_roll` and `hull_part_socket`. Back to the part as drawn
    /// whenever the part in hand changes.
    pub(crate) mount: MountPose,
    /// The pointer over the view, in logical window pixels, while it is
    /// there; the ghost is solved under it.
    pub(crate) pointer: Option<Vec2>,
    /// The ghost's outline for a valid and for a refused placement.
    pub(crate) mat_ghost_go: Option<Handle<StandardMaterial>>,
    pub(crate) mat_ghost_no: Option<Handle<StandardMaterial>>,
    /// The translucent Danger fill of a block a delete of the selection would
    /// cut off the dock; `sync_hull_target_face` swaps it in and back out.
    pub(crate) mat_fill_severed: Option<Handle<StandardMaterial>>,
    /// The dim outline of the docked station's sections.
    pub(crate) mat_station: Option<Handle<StandardMaterial>>,
    /// The docked station's outlines in the scene, and the scene root and
    /// partner they were drawn for.
    pub(crate) station_blocks: Vec<Entity>,
    pub(crate) station_drawn: Option<(Entity, Option<Entity>)>,
    /// The docked station's colliders the outlines draw, in ship-local
    /// space: the volume the add fit refuses a part against.
    pub(crate) station_colliders: Vec<PlacedSectionCollider>,
    /// Which view of the page shows. Back to Sections when the pane closes
    /// or the ship leaves a station that refits.
    pub(crate) view: HullViewType,
    /// The lost design section the Section panel shows, picked on its dark
    /// block or its badge in the view. A live selection clears it.
    pub(crate) selected_lost: Option<String>,
    /// The Catalogue view's filter, sort and picked part.
    pub(crate) catalogue: CatalogueState,
}

/// Which view the Hull page shows: the ship's sections over its 3D view, or
/// the parts the player holds blueprints of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HullViewType {
    /// The 3D view, the Hull panel and the Section panel.
    #[default]
    Sections,
    /// The parts table and the part detail. Only at a station that refits.
    Catalogue,
}

impl HullRuntime {
    /// Which view of the page shows.
    pub fn view(&self) -> HullViewType {
        self.view
    }

    /// The lost design section the Section panel shows, if any.
    pub fn selected_lost(&self) -> Option<&str> {
        self.selected_lost.as_deref()
    }

    /// The translucent block fill of a status tone at a family's alpha.
    pub(super) fn tone_fill(
        &self,
        tone: UiColorType,
        alpha: f32,
    ) -> Option<&Handle<StandardMaterial>> {
        self.mat_tones
            .iter()
            .find(|(of, at, _)| *of == tone && *at == alpha)
            .map(|(.., material)| material)
    }

    /// Whether a section rebind capture owns the keys: waiting for its key,
    /// or holding the key it just took until it is released. While it does,
    /// global keys such as `;` and the view's own keys must refuse it.
    pub fn rebind_armed(&self) -> bool {
        self.rebinding.is_some() || self.rebind_swallow
    }

    /// The selected section, if any.
    pub fn selected(&self) -> Option<Entity> {
        self.selected
    }

    /// The picked section, live or lost. A live pick clears a lost one, so
    /// at most one is set.
    pub(crate) fn pick(&self) -> Option<HullPickType> {
        self.selected
            .map(HullPickType::Live)
            .or_else(|| self.selected_lost.clone().map(HullPickType::Lost))
    }

    /// The Catalogue view's type filter.
    pub fn catalogue_filter(&self) -> GalleryCategory {
        self.catalogue.filter
    }

    /// The part the Catalogue view's detail shows, if any.
    pub fn catalogue_picked(&self) -> Option<&str> {
        self.catalogue.picked.as_deref()
    }

    /// How the part in hand mates its socket.
    pub fn mount(&self) -> MountPose {
        self.mount
    }

    /// The docked station's colliders near the ship, in ship-local space,
    /// as the Hull view draws them and the add fit refuses against them.
    /// Empty while undocked or while the pane is closed.
    pub fn station_colliders(&self) -> &[PlacedSectionCollider] {
        &self.station_colliders
    }

    /// Whether the selection can be deleted now: `None` while there is no
    /// selection, else the parts a delete gives back or the gate the refused
    /// Delete wears.
    pub fn delete_verdict(&self) -> Option<Result<&BTreeMap<ItemDesignId, u32>, &VerbGate>> {
        self.delete_verdict
            .as_ref()
            .map(|verdict| verdict.as_ref().map_err(|refusal| &refusal.gate))
    }

    /// The gate of the panel's Delete: hidden with no verdict or at a dock
    /// that does not refit, ready while the delete holds.
    pub fn delete_gate(&self) -> VerbGate {
        match self.delete_verdict() {
            None => VerbGate::Hidden,
            Some(Ok(_)) => VerbGate::Ready,
            Some(Err(gate)) => gate.clone(),
        }
    }

    /// The live sections a delete of the selection would cut off the dock,
    /// outlined in the Danger colour in the view; empty unless the delete is
    /// refused for splitting the ship.
    pub fn delete_severed(&self) -> &[Entity] {
        match &self.delete_verdict {
            Some(Err(refusal)) => &refusal.severed,
            _ => &[],
        }
    }
}

/// Build the schematic block scene + camera when the Hull pane opens, tear it down on
/// close, and keep one block per live section and per lost section while it is
/// open.
///
/// Damage, or a station add, delete or rebuild, changes the section tree under an
/// open pane. Only the blocks and the mate overlay follow it; the camera, its
/// orbit and the selection stay as the player left them.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the panel, its camera and the ship it draws"
)]
pub(crate) fn manage_hull_scene(
    mut commands: Commands,
    pause: Res<State<PauseStates>>,
    close: Res<NovaOsCloseTransition>,
    pane: Res<InterfacePaneType>,
    theme: Res<ActiveUiTheme>,
    mut runtime: ResMut<HullRuntime>,
    mut held: ResMut<HeldPart>,
    images: Option<ResMut<Assets<Image>>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    sections: HullSections,
    site: StationSite,
    q_coded: Query<(), Added<SectionCode>>,
    q_design: Query<(), Changed<ShipDesignSections>>,
    mut removed: RemovedComponents<SectionMarker>,
) {
    // Shown, not active: the scene, camera and selection survive the command
    // modal over the pane. Input gates on the pane owning the screen instead.
    let active = interface_shown(&pause, &close) && *pane == InterfacePaneType::Hull;
    // Read every frame, so a despawn from before the pane opened is not
    // taken for a change to the open scene.
    let tree_changed = removed.read().count() > 0 || !q_coded.is_empty() || !q_design.is_empty();
    // A new subject on the open pane (a Switch, or the subject lost) builds
    // the scene afresh, as an open does.
    let resubject = active && runtime.active && sections.subject_changed();
    if active == runtime.active && !resubject {
        // A theme switch repaints the open scene's materials in place.
        if active && theme.is_changed() {
            if let Some(mut materials) = materials {
                paint_hull_materials(&mut runtime, &theme, &mut materials);
            }
        }
        if active && tree_changed {
            if let Some(mut meshes) = meshes {
                let lost = lost_sections(&sections, &site);
                reconcile_hull_blocks(&mut commands, &mut runtime, &mut meshes, &sections, lost);
            }
        }
        return;
    }
    runtime.active = active;
    // A part in hand belongs to one visit: the pane opens and closes empty.
    if held.0.is_some() {
        held.0 = None;
    }

    if !active || resubject {
        if let Some(root) = runtime.scene_root.take() {
            commands.entity(root).despawn();
        }
        for (_, blip) in runtime.blips.drain() {
            commands.entity(blip).try_despawn();
        }
        for (_, blip) in runtime.lost_blips.drain() {
            commands.entity(blip).try_despawn();
        }
        // The blocks and the overlay went with the scene root.
        runtime.blocks.clear();
        runtime.lost_blocks.clear();
        runtime.mate_overlay = None;
        runtime.target_face = None;
        runtime.image = None;
        runtime.selected = None;
        runtime.repair_target = None;
        runtime.requested_plates = None;
        runtime.rebind_refused = None;
        runtime.rebinding = None;
        runtime.rebind_awaiting_release = false;
        runtime.rebind_swallow = false;
        runtime.show_mates = false;
        runtime.mount = MountPose::default();
        runtime.pointer = None;
        // The outlines went with the scene root.
        runtime.station_blocks.clear();
        runtime.station_drawn = None;
        runtime.station_colliders.clear();
        runtime.view = HullViewType::Sections;
        runtime.selected_lost = None;
        runtime.catalogue.picked = None;
        #[cfg(not(target_arch = "wasm32"))]
        {
            runtime.rescue = None;
        }
        if !active {
            return;
        }
    }

    let (Some(mut images), Some(mut meshes), Some(mut materials)) = (images, meshes, materials)
    else {
        return;
    };

    let views = sections.collect();
    runtime.show_mates = false;
    let lost = lost_sections(&sections, &site);
    let boxes = framing_boxes(&views, &lost);
    let (centroid, radius) = hull_framing(&boxes);

    let image = images.add(new_render_target_image(UVec2::splat(64)));
    runtime.image = Some(image.clone());

    paint_hull_materials(&mut runtime, &theme, &mut materials);

    let scene_root = commands
        .spawn((
            HullSceneRoot,
            Name::new("NovaOsShipScene"),
            Transform::default(),
            Visibility::Visible,
        ))
        .id();

    commands.spawn((
        HullCameraMarker,
        Name::new("NovaOsShipCamera"),
        Camera3d::default(),
        Camera {
            order: HULL_CAMERA_ORDER,
            clear_color: ClearColorConfig::Custom(theme.color(UiColorType::Surface)),
            is_active: true,
            ..default()
        },
        RenderTarget::Image(ImageRenderTarget {
            handle: image,
            scale_factor: 1.0,
        }),
        Transform::from_translation(
            centroid + orbit_eye(radius, HULL_THETA_DEFAULT, HULL_PHI_DEFAULT),
        )
        .looking_at(centroid, Vec3::Y),
        RenderLayers::layer(HULL_LAYER),
        HullOrbit {
            theta: HULL_THETA_DEFAULT,
            phi: HULL_PHI_DEFAULT,
            radius,
            center: centroid,
            center_target: centroid,
            center_home: centroid,
            // Treat the default selection as already centered at home, so the app
            // OPENS framed on the whole ship instead of chasing section 0 on frame 1.
            centered_on: views.first().map(|v| HullPickType::Live(v.entity)),
        },
        ChildOf(scene_root),
    ));

    // One shared unit-cube edge mesh, scaled per block by the outline's transform.
    runtime.edge_mesh = Some(meshes.add(cuboid_edges()));
    runtime.scene_root = Some(scene_root);
    for view in &views {
        let block = spawn_hull_block(&mut commands, &runtime, &mut meshes, view);
        runtime.blocks.insert(view.entity, block);
    }
    runtime.mate_overlay = spawn_mate_overlay(&mut commands, &runtime, &mut meshes, &views);
    // The foremost block, live or lost, which the bow arrow starts clear of.
    let bow = boxes
        .iter()
        .map(|(at, half)| at.z - half.max_element())
        .fold(f32::INFINITY, f32::min);
    respawn_lost_blocks(&mut commands, &mut runtime, &mut meshes, lost);
    if let Some(material) = runtime.mat_target_face.clone() {
        let face = commands
            .spawn((
                HullTargetFace,
                Name::new("HullTargetFace"),
                Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))),
                MeshMaterial3d(material),
                Transform::default(),
                Visibility::Hidden,
                RenderLayers::layer(HULL_LAYER),
                ChildOf(scene_root),
            ))
            .id();
        runtime.target_face = Some(face);
    }

    // Bow is ship-local -Z. The arrow starts clear of the foremost block and
    // points away from the hull, so the view reads fore and aft.
    if let Some(bow_mat) = runtime.mat_bow.clone().filter(|_| bow.is_finite()) {
        let length = radius * 0.2;
        let gap = length * 0.15;
        let shaft = length * 0.03;
        let point_back = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        commands.spawn((
            Mesh3d(meshes.add(Cylinder::new(shaft, length * 0.7))),
            MeshMaterial3d(bow_mat.clone()),
            Transform::from_translation(Vec3::new(
                centroid.x,
                centroid.y,
                bow - gap - length * 0.35,
            ))
            .with_rotation(point_back),
            RenderLayers::layer(HULL_LAYER),
            ChildOf(scene_root),
        ));
        commands.spawn((
            Mesh3d(meshes.add(Cone {
                radius: shaft * 3.5,
                height: length * 0.3,
            })),
            MeshMaterial3d(bow_mat),
            Transform::from_translation(Vec3::new(
                centroid.x,
                centroid.y,
                bow - gap - length * 0.85,
            ))
            .with_rotation(point_back),
            RenderLayers::layer(HULL_LAYER),
            ChildOf(scene_root),
        ));
    }

    // Default the selection to the first section so the panel is useful at once.
    runtime.selected = views.first().map(|v| v.entity);
}

/// Make every Hull scene material in `theme`'s colours. A material that exists
/// is overwritten under its handle, so a repaint reaches what already wears it.
fn paint_hull_materials(
    runtime: &mut HullRuntime,
    theme: &ActiveUiTheme,
    materials: &mut Assets<StandardMaterial>,
) {
    let mut paint = |handle: Option<Handle<StandardMaterial>>, material: StandardMaterial| {
        if let Some(handle) = handle {
            if let Some(mut shown) = materials.get_mut(&handle) {
                *shown = material;
                return handle;
            }
        }
        materials.add(material)
    };

    // The ghost's fill per section family.
    let old = std::mem::take(&mut runtime.mat_blocks);
    runtime.mat_blocks = SectionIconType::ALL
        .map(|icon| {
            let color = theme.color_alpha(icon.color(), icon.block_alpha());
            paint(old.get(icon as usize).cloned(), unlit(color))
        })
        .to_vec();
    // Every colour `HullSectionView::block_color` returns.
    let tones = [
        UiColorType::Text,
        UiColorType::Accent,
        UiColorType::Danger,
        UiColorType::TextMuted,
    ];
    let old = std::mem::take(&mut runtime.mat_tones);
    for tone in tones {
        for family in SectionIconType::ALL {
            let alpha = block_fill_alpha(family, tone);
            if runtime.tone_fill(tone, alpha).is_none() {
                let handle = old
                    .iter()
                    .find(|(of, at, _)| *of == tone && *at == alpha)
                    .map(|(.., handle)| handle.clone());
                let handle = paint(handle, unlit(theme.color_alpha(tone, alpha)));
                runtime.mat_tones.push((tone, alpha, handle));
            }
        }
    }
    // Darker than the tone, so the accent plate on the target face reads
    // against it.
    let surface = theme.color(UiColorType::Surface);
    let old = std::mem::take(&mut runtime.mat_tones_solid);
    runtime.mat_tones_solid = tones
        .map(|tone| {
            let handle = old
                .iter()
                .find(|(of, _)| *of == tone)
                .map(|(_, handle)| handle.clone());
            let color = theme.color(tone).mix(&surface, 0.45);
            (tone, paint(handle, solid(color)))
        })
        .to_vec();

    let accent = theme.color(UiColorType::Accent);
    let mut repaint = |slot: &mut Option<Handle<StandardMaterial>>, material| {
        *slot = Some(paint(slot.take(), material));
    };
    repaint(&mut runtime.mat_target_face, solid(accent));
    repaint(&mut runtime.mat_mates, unlit(accent));
    repaint(
        &mut runtime.mat_bow,
        unlit(theme.color_alpha(UiColorType::Accent, 0.9)),
    );
    repaint(
        &mut runtime.mat_outline,
        unlit(theme.color_alpha(UiColorType::Text, 0.95)),
    );
    repaint(&mut runtime.mat_outline_selected, unlit(accent));
    repaint(
        &mut runtime.mat_ghost_go,
        unlit(theme.color(UiColorType::Nominal)),
    );
    repaint(
        &mut runtime.mat_ghost_no,
        unlit(theme.color(UiColorType::Danger)),
    );
    // Denser than any tone fill, so a cut-off block reads through the
    // neighbours and the docked station's outlines over it.
    repaint(
        &mut runtime.mat_fill_severed,
        unlit(theme.color_alpha(UiColorType::Danger, 0.6)),
    );
    repaint(
        &mut runtime.mat_station,
        unlit(theme.color_alpha(UiColorType::TextSecondary, 0.45)),
    );
    repaint(
        &mut runtime.mat_lost,
        unlit(theme.color_alpha(UiColorType::Shadow, 0.5)),
    );
}

/// Despawn the blocks of sections that are gone, spawn one for each new
/// section, and rebuild the lost blocks and the mate overlay over the new tree.
fn reconcile_hull_blocks(
    commands: &mut Commands,
    runtime: &mut HullRuntime,
    meshes: &mut Assets<Mesh>,
    sections: &HullSections,
    lost: Vec<HullLostBlock>,
) {
    respawn_lost_blocks(commands, runtime, meshes, lost);
    let views = sections.collect();
    let live: BTreeSet<Entity> = views.iter().map(|view| view.entity).collect();
    runtime.blocks.retain(|section, block| {
        let keep = live.contains(section);
        if !keep {
            commands.entity(*block).try_despawn();
        }
        keep
    });
    for view in &views {
        if !runtime.blocks.contains_key(&view.entity) {
            let block = spawn_hull_block(commands, runtime, meshes, view);
            runtime.blocks.insert(view.entity, block);
        }
    }
    if let Some(overlay) = runtime.mate_overlay.take() {
        commands.entity(overlay).try_despawn();
    }
    runtime.mate_overlay = spawn_mate_overlay(commands, runtime, meshes, &views);
}

/// The lost sections of the shown hull, in design order. None for a hull shown
/// read-only, or for one with no design.
fn lost_sections(sections: &HullSections, site: &StationSite) -> Vec<HullLostBlock> {
    if sections.read_only() {
        return Vec::new();
    }
    // Any service resolves the same design and live sections.
    let Some(resolved) = site.resolve(StationSiteType::Docked) else {
        return Vec::new();
    };
    let codes = resolved.codes();
    resolved
        .lost()
        .map(|section| HullLostBlock {
            section: section.id.clone(),
            code: codes
                .get(&section.id)
                .expect("a lost section is a section of the design")
                .to_string(),
            family: SectionIconType::of(section.config.kind.class()),
            local: Transform::from_translation(section.position).with_rotation(section.rotation),
            half_extents: section
                .config
                .base
                .collider
                .unwrap_or_default()
                .aabb_half_extents(),
        })
        .collect()
}

/// Replace the lost blocks with one per section of `lost`, shaped as a live
/// block: a dark fill inside a dashed outline at the full collider size.
fn respawn_lost_blocks(
    commands: &mut Commands,
    runtime: &mut HullRuntime,
    meshes: &mut Assets<Mesh>,
    lost: Vec<HullLostBlock>,
) {
    for block in runtime.lost_blocks.drain(..) {
        commands.entity(block).try_despawn();
    }
    for lost in lost {
        let full = (lost.half_extents * 2.0).max(Vec3::splat(0.2));
        let fill = full * HULL_BLOCK_FILL_SCALE;
        let mut block = commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(fill.x, fill.y, fill.z))),
            lost.local,
            RenderLayers::layer(HULL_LAYER),
            lost,
        ));
        if let Some(root) = runtime.scene_root {
            block.insert(ChildOf(root));
        }
        if let Some(material) = &runtime.mat_lost {
            block.insert(MeshMaterial3d(material.clone()));
        }
        let edges = meshes.add(dashed_cuboid_edges(full));
        spawn_block_outline(&mut block, runtime, Some(edges), full);
        runtime.lost_blocks.push(block.id());
    }
}

/// The box outline of a block: the unit `edges` mesh at its `full` collider
/// size.
fn spawn_block_outline(
    block: &mut EntityCommands,
    runtime: &HullRuntime,
    edges: Option<Handle<Mesh>>,
    full: Vec3,
) {
    if let (Some(edges), Some(outline)) = (edges, &runtime.mat_outline) {
        block.with_children(|block| {
            block.spawn((
                HullBlockOutline,
                Mesh3d(edges),
                MeshMaterial3d(outline.clone()),
                // Unit edges scaled to the FULL collider size (the fill inside
                // is smaller, so the outline frames it with a visible gap).
                Transform::from_scale(full),
                RenderLayers::layer(HULL_LAYER),
            ));
        });
    }
}

/// One docked-station section outline in the Hull view: not a block of the
/// ship, so it is never picked, selected or placed on.
#[derive(Component)]
pub(crate) struct HullStationBlock;

/// Draw the docked station's sections near the ship
/// ([`StationSite::partner_colliders`]) as dim outlines in the scene's
/// ship-local space, so a part the add fit refuses against the station is
/// seen beside what it hits. Redrawn when the scene opens or the partner
/// changes; undocked, nothing is drawn.
pub(crate) fn sync_hull_station_blocks(
    mut commands: Commands,
    mut runtime: ResMut<HullRuntime>,
    site: StationSite,
) {
    let Some(root) = runtime.scene_root else {
        return;
    };
    let resolved = site.resolve(StationSiteType::Refit);
    let partner = resolved
        .as_ref()
        .and_then(|resolved| resolved.partner)
        .map(|(partner, ..)| partner);
    if runtime.station_drawn == Some((root, partner)) {
        return;
    }
    for block in runtime.station_blocks.drain(..) {
        commands.entity(block).try_despawn();
    }
    runtime.station_drawn = Some((root, partner));
    runtime.station_colliders.clear();
    let (Some(resolved), Some(edges), Some(material)) = (
        resolved,
        runtime.edge_mesh.clone(),
        runtime.mat_station.clone(),
    ) else {
        return;
    };
    let colliders = site.partner_colliders(&resolved);
    let blocks: Vec<Entity> = colliders
        .iter()
        .map(|placed| {
            let full = (placed.collider.aabb_half_extents() * 2.0).max(Vec3::splat(0.2));
            commands
                .spawn((
                    HullStationBlock,
                    Mesh3d(edges.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform {
                        translation: placed.position,
                        rotation: placed.rotation,
                        scale: full,
                    },
                    RenderLayers::layer(HULL_LAYER),
                    ChildOf(root),
                ))
                .id()
        })
        .collect();
    debug!(
        "ship view: {} docked station sections drawn near the ship",
        blocks.len()
    );
    runtime.station_blocks = blocks;
    runtime.station_colliders = colliders;
}

/// One proxy per section: a health-toned fill shrunk to leave a GAP to its
/// neighbours, wrapped in a box OUTLINE at the full collider size. The gap
/// and outline keep adjacent sections from merging.
fn spawn_hull_block(
    commands: &mut Commands,
    runtime: &HullRuntime,
    meshes: &mut Assets<Mesh>,
    view: &HullSectionView,
) -> Entity {
    let full = (view.half_extents * 2.0).max(Vec3::splat(0.2));
    let fill = full * HULL_BLOCK_FILL_SCALE;
    let family = SectionIconType::of(view.kind);
    let tone = view.block_color();
    let mut block = commands.spawn((
        HullBlock {
            section: view.entity,
            family,
            tone,
            full,
        },
        Mesh3d(meshes.add(Cuboid::new(fill.x, fill.y, fill.z))),
        Transform {
            translation: view.local.translation,
            rotation: view.local.rotation,
            scale: Vec3::ONE,
        },
        RenderLayers::layer(HULL_LAYER),
    ));
    if let Some(root) = runtime.scene_root {
        block.insert(ChildOf(root));
    }
    if let Some(material) = runtime.tone_fill(tone, block_fill_alpha(family, tone)) {
        block.insert(MeshMaterial3d(material.clone()));
    }
    spawn_block_outline(&mut block, runtime, runtime.edge_mesh.clone(), full);
    block.id()
}

/// The structural mate overlay over `views`, shown as `show_mates` says.
/// `None` when no two sections mate.
fn spawn_mate_overlay(
    commands: &mut Commands,
    runtime: &HullRuntime,
    meshes: &mut Assets<Mesh>,
    views: &[HullSectionView],
) -> Option<Entity> {
    let mesh = mate_edges_mesh(views)?;
    let mut overlay = commands.spawn((
        HullMateOverlay,
        Mesh3d(meshes.add(mesh)),
        Transform::default(),
        if runtime.show_mates {
            Visibility::Visible
        } else {
            Visibility::Hidden
        },
        RenderLayers::layer(HULL_LAYER),
    ));
    if let Some(root) = runtime.scene_root {
        overlay.insert(ChildOf(root));
    }
    if let Some(material) = &runtime.mat_mates {
        overlay.insert(MeshMaterial3d(material.clone()));
    }
    Some(overlay.id())
}

/// The `(centre, half extents)` box of every live and lost section, the input
/// of [`hull_framing`].
fn framing_boxes<'a>(
    views: &[HullSectionView],
    lost: impl IntoIterator<Item = &'a HullLostBlock>,
) -> Vec<(Vec3, Vec3)> {
    views
        .iter()
        .map(|view| (view.local.translation, view.half_extents))
        .chain(
            lost.into_iter()
                .map(|lost| (lost.local.translation, lost.half_extents)),
        )
        .collect()
}

/// The whole-ship framing in ship-local space: the centroid of the section
/// boxes, each a `(centre, half extents)` pair, and the orbit radius that fits
/// the furthest one. The pane passes its live and its lost sections.
pub fn hull_framing(boxes: &[(Vec3, Vec3)]) -> (Vec3, f32) {
    let centroid = if boxes.is_empty() {
        Vec3::ZERO
    } else {
        boxes.iter().map(|(at, _)| *at).sum::<Vec3>() / boxes.len() as f32
    };
    let extent = boxes
        .iter()
        .map(|(at, half)| (*at - centroid).length() + half.max_element())
        .fold(2.0_f32, f32::max);
    (
        centroid,
        (extent * 2.6).clamp(SHIP_RADIUS_MIN, SHIP_RADIUS_MAX),
    )
}

/// Keep the offscreen image sized 1:1 to the viewport node and patch the image
/// handle onto the viewport.
pub(crate) fn reconcile_hull_target(
    runtime: Res<HullRuntime>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut q_viewport: Query<(&ComputedNode, &mut ImageNode), With<HullViewportMarker>>,
    mut q_camera: Query<(&mut Camera, &mut Projection), With<HullCameraMarker>>,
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

/// Drive the ship camera transform from its orbit state.
pub(crate) fn drive_hull_camera(
    time: Res<Time<Real>>,
    mut q_camera: Query<(&mut Transform, &mut HullOrbit), With<HullCameraMarker>>,
) {
    let Ok((mut transform, mut orbit)) = q_camera.single_mut() else {
        return;
    };
    orbit.center = ease_orbit_center(orbit.center, orbit.center_target, time.delta_secs());
    let eye = orbit.center + orbit_eye(orbit.radius, orbit.theta, orbit.phi);
    *transform = Transform::from_translation(eye).looking_at(orbit.center, Vec3::Y);
}

/// One frame of the orbit center chasing `target` over `dt` seconds.
///
/// A frame-rate independent exponential ease (`1 - exp(-k * dt)`), so a
/// selection glides the view onto the section instead of jumping to it.
pub fn ease_orbit_center(center: Vec3, target: Vec3, dt: f32) -> Vec3 {
    let alpha = 1.0 - (-HULL_CENTER_EASE * dt).exp();
    center.lerp(target, alpha)
}

/// Read the keyboard/mouse while the Hull pane is showing: orbit, cycle the
/// selection, and raise repair on the selected section. The wheel zooms
/// only while the pointer is off the side column, which scrolls under it.
///
/// Runs in every input mode and acts only under [`InputMode::Normal`] in the
/// Sections view: a focused repair field types the pane's keys, and the
/// Catalogue view's wheel scrolls its panels. The pointer is drained either
/// way, because the interface pauses the fixed step that ages messages, and
/// wheel travel the Catalogue scrolled with would zoom the view once it
/// returns to Sections.
///
/// With a part in hand the tilt keys roll it and cycle its mating socket
/// instead (`hull_part_roll` and `hull_part_socket` follow them), as the
/// editor's R and F do.
#[expect(
    clippy::too_many_arguments,
    reason = "the pane input beside the camera, the overlay and the panel hover"
)]
pub(crate) fn hull_input(
    mut input: NovaOsAppInput,
    mut runtime: ResMut<HullRuntime>,
    held: Res<HeldPart>,
    sections: HullSections,
    catalogue: Option<Res<GameSections>>,
    mut presses: MessageWriter<SectionRecoveryCommand>,
    mut deletes: MessageWriter<SectionDeleteCommand>,
    q_ids: Query<&EntityId, With<SectionMarker>>,
    q_inventory: Query<(&ShipInventory, Option<&ShipRepairJobs>), With<PlayerSpaceshipMarker>>,
    mut q_camera: Query<&mut HullOrbit, With<HullCameraMarker>>,
    mut q_mates: Query<&mut Visibility, With<HullMateOverlay>>,
    q_panel: Query<&bevy::picking::hover::Hovered, With<HullScrollMarker>>,
    mode: Option<Res<InputMode>>,
    preview: Res<super::catalogue::HullPartPreview>,
    q_lost: Query<&HullLostBlock>,
) {
    let Some((motion_delta, wheel_delta)) = input.active_pointer(InterfacePaneType::Hull) else {
        return;
    };
    if mode.is_some_and(|mode| *mode != InputMode::Normal) || runtime.view != HullViewType::Sections
    {
        return;
    }
    // A right press that began on the Catalogue's part preview is the
    // preview's until release, even once the view switches here.
    if preview.owns_pointer() {
        return;
    }
    let dt = input.dt();

    if runtime.rebind_armed() {
        return;
    }

    let held_sockets = held.id().map(|prototype| {
        catalogue
            .as_deref()
            .and_then(|catalogue| catalogue.get_section(prototype))
            .map_or(0, |part| part.base.link_points.len())
    });
    if let Some(sockets) = held_sockets {
        if input.just_pressed("hull_part_roll") {
            runtime.mount.step_roll(false);
        }
        if input.just_pressed("hull_part_socket") {
            runtime.mount.step_source(sockets, false);
        }
    }

    if let Ok(mut orbit) = q_camera.single_mut() {
        // The shared viewer's rates, the editor's controls.
        let mut gesture = OrbitGesture::read_ship(&input, motion_delta);
        if held_sockets.is_some() {
            gesture.tilt_up = false;
            gesture.tilt_down = false;
        }
        if !gesture.is_idle() {
            let (theta, phi) = gesture.apply_ship(dt, orbit.theta, orbit.phi);
            orbit.theta = theta;
            orbit.phi = phi;
        }
        // The zoom clamp is the ship's own: a hull has a fixed reach, where the
        // map's ceiling tracks the live contact spread.
        let over_panel = q_panel.iter().any(|hovered| hovered.get());
        if wheel_delta != 0.0 && !over_panel {
            orbit.radius = zoom_radius(orbit.radius, wheel_delta, SHIP_RADIUS_MIN, SHIP_RADIUS_MAX);
        }
    }

    if input.just_pressed("hull_mates") {
        runtime.show_mates = !runtime.show_mates;
        for mut visibility in &mut q_mates {
            *visibility = if runtime.show_mates {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
    }

    let list = sections.collect();
    if list.is_empty() {
        return;
    }
    // Cycle the selection.
    let forward = input.just_pressed("viewer_next");
    let backward = input.just_pressed("viewer_prev");
    if forward || backward {
        let current = runtime
            .selected
            .and_then(|sel| list.iter().position(|v| v.entity == sel));
        if let Some(next) = cycle_index(current, list.len(), forward) {
            runtime.selected = Some(list[next].entity);
        }
    }

    // Reconcile the orbit center after any selection change this frame. This is
    // the single funnel for the cycle actions, blip clicks, and the default
    // selection: each caller only sets `runtime.selected`, and the center
    // chases it here.
    if let Ok(mut orbit) = q_camera.single_mut() {
        if input.just_pressed("viewer_reframe") {
            let radius = hull_framing(&framing_boxes(&list, &q_lost)).1;
            reset_hull_orbit(&mut orbit, radius, runtime.pick());
        } else if runtime.pick() != orbit.centered_on {
            // Pick changed: ease the center onto the newly picked section's
            // local position (same scene frame as the blips, so no
            // reprojection): a live section's pose, or a lost one's design
            // pose. The radius stays, so a pick recenters and never zooms.
            // An added section is selected before `HullSections` lists it,
            // and a lost block spawns a frame after its section is lost. The
            // pick stays unconsumed until it is drawn, so the view still eases
            // onto it.
            let pick = runtime.pick();
            let target = match &pick {
                Some(HullPickType::Live(sel)) => list
                    .iter()
                    .find(|v| v.entity == *sel)
                    .map(|view| view.local.translation),
                Some(HullPickType::Lost(id)) => q_lost
                    .iter()
                    .find(|lost| lost.section == *id)
                    .map(|lost| lost.local.translation),
                None => None,
            };
            match (pick, target) {
                (Some(pick), Some(target)) => {
                    orbit.center_target = target;
                    orbit.centered_on = Some(pick);
                }
                (None, _) => orbit.centered_on = None,
                (Some(_), None) => {}
            }
        }
    }

    // A changed selection starts at its own current Max, before either P or a
    // panel click can reuse a quantity from the previous section.
    if runtime.repair_target != runtime.selected {
        let view = runtime
            .selected
            .and_then(|sel| list.iter().find(|view| view.entity == sel));
        // Mid-transition the pane can be active a frame before the player
        // ship's ShipInventory exists; treat it as empty stock rather than
        // panicking, and leave the draft unowned until the stock arrives.
        let stock = view
            .zip(q_inventory.single().ok())
            .map(|(view, (stock, jobs))| free_plates(stock, jobs, &view.repair_rule.0));
        runtime.requested_plates = view.map(|view| {
            plate_repair_limit(
                view.health.as_ref(),
                view.disabled,
                stock.unwrap_or(0),
                view.repair_rule.1,
            )
        });
        if runtime.selected.is_none()
            || (stock.is_some()
                && view.is_none_or(|view| {
                    plate_repair_limit(
                        view.health.as_ref(),
                        view.disabled,
                        u32::MAX,
                        view.repair_rule.1,
                    ) > 0
                }))
        {
            runtime.repair_target = runtime.selected;
        }
    }
    // What the app does to the section it has selected. Route mutation actions
    // through their shared seams. A hull shown read-only takes none.
    if sections.read_only() {
        return;
    }
    if let Some(sel) = runtime.selected {
        if input.just_pressed("hull_rebind")
            && list
                .iter()
                .find(|view| view.entity == sel)
                .is_some_and(|view| view.bindings.is_some())
        {
            runtime.rebinding = Some(sel);
            runtime.rebind_awaiting_release = true;
            runtime.rebind_refused = None;
            return;
        }
        // A refused Delete is disabled on the button; the key does nothing
        // more.
        if input.just_pressed("hull_delete") && matches!(runtime.delete_verdict, Some(Ok(_))) {
            deletes.write(SectionDeleteCommand { target: sel });
        }
        // A refused draft is sent too: the handler buzzes it.
        if input.just_pressed("hull_repair") {
            if let Ok(id) = q_ids.get(sel) {
                presses.write(SectionRecoveryCommand {
                    section: id.0.clone(),
                    ask: RecoveryAskType::Repair {
                        plates: runtime.requested_plates.unwrap_or(0),
                    },
                });
            }
        }
    }
}

/// Give the SELECTED section's box outline, live or lost, the accent material, the outline
/// of every section a delete of the selection would cut off the dock
/// ([`HullRuntime::delete_severed`]) the Danger one the refused ghost wears,
/// and every other block's outline the base one. A picked lost block's outline
/// also takes the solid edges, and its dashes back when unpicked. The fill is
/// `sync_hull_target_face`'s: the health tone, or the Danger fill on a
/// severed block.
pub(crate) fn update_hull_blocks(
    runtime: Res<HullRuntime>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mut q_outline: Query<
        (
            &ChildOf,
            &Transform,
            &mut Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        With<HullBlockOutline>,
    >,
    q_block: Query<&HullBlock>,
    q_lost: Query<&HullLostBlock>,
) {
    if !runtime.active {
        return;
    }
    let (Some(base), Some(selected), Some(severed), Some(edges), Some(mut meshes)) = (
        &runtime.mat_outline,
        &runtime.mat_outline_selected,
        &runtime.mat_ghost_no,
        &runtime.edge_mesh,
        meshes,
    ) else {
        return;
    };
    for (parent, pose, mut mesh, mut material) in &mut q_outline {
        // The section identity lives on the parent block, not the outline.
        let want = if let Ok(block) = q_block.get(parent.0) {
            if runtime.selected == Some(block.section) {
                selected
            } else if runtime.delete_severed().contains(&block.section) {
                severed
            } else {
                base
            }
        } else if let Ok(lost) = q_lost.get(parent.0) {
            let picked = runtime.selected_lost.as_deref() == Some(lost.section.as_str());
            if picked && mesh.0 != *edges {
                mesh.0 = edges.clone();
            } else if !picked && mesh.0 == *edges {
                // The outline's scale is the block's full size.
                mesh.0 = meshes.add(dashed_cuboid_edges(pose.scale));
            }
            if picked {
                selected
            } else {
                base
            }
        } else {
            continue;
        };
        if material.0 != *want {
            material.0 = want.clone();
        }
    }
}

/// Project each section through the ship camera into the viewport and keep a
/// clickable badge per live and lost section in sync, and each live block's
/// health tone with it. Writes only what changed: a carrier has two thousand badges.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the panel, its camera and the ship it draws"
)]
pub(crate) fn project_hull_blips(
    mut commands: Commands,
    mut runtime: ResMut<HullRuntime>,
    icons: Res<InterfaceIcons>,
    sections: HullSections,
    q_camera: Query<(&Camera, &GlobalTransform), With<HullCameraMarker>>,
    q_viewport: Query<(Entity, &ComputedNode), With<HullViewportMarker>>,
    mut q_blip: Query<
        (&mut Node, &mut Visibility, &mut ThemedBorder, &Children),
        (
            Or<(With<HullBlip>, With<HullLostBlip>)>,
            Without<HullStatusPip>,
        ),
    >,
    q_lost: Query<(Entity, &HullLostBlock)>,
    mut q_pip: Query<(&mut ThemedFill, &mut ThemedBorder), With<HullStatusPip>>,
    mut q_icon: Query<&mut ThemedImageTint>,
    mut q_block: Query<&mut HullBlock>,
    preview: Res<HullPlacementPreview>,
    held: Res<HeldPart>,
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
    let list = sections.collect();
    // The badge of the block a held part aims at would sit on the face the
    // part mounts on, so it hides while the part is aimed there.
    let aimed = held.id().and(preview.hovered);
    // Put one badge over the scene position `at`, and ring it while selected.
    let sync_badge = |node: &mut Mut<Node>,
                      visibility: &mut Mut<Visibility>,
                      border: &mut Mut<ThemedBorder>,
                      at: Vec3,
                      covered: bool,
                      selected: bool| {
        if !stale_camera {
            // Project the section's SCENE-space position (its local offset - the
            // scene root is anchored at the origin, so blocks and blips share this
            // frame). Projecting the world position would only line up when the ship
            // sits at the world origin, so blips would drift off the blocks in flight.
            let projected = camera
                .world_to_viewport(cam_gt, at)
                .ok()
                .map(|p| p * to_logical)
                .filter(|p| p.x >= 0.0 && p.y >= 0.0 && p.x <= size.x && p.y <= size.y);
            if let Some(p) = projected {
                let left = Val::Px(p.x - HULL_BLIP_PX * 0.5);
                let top = Val::Px(p.y - HULL_BLIP_PX * 0.5);
                if node.left != left || node.top != top {
                    node.left = left;
                    node.top = top;
                }
            }
            visibility.set_if_neq(match projected {
                Some(_) if !covered => Visibility::Inherited,
                _ => Visibility::Hidden,
            });
        }
        let alpha = if selected { 1.0 } else { 0.0 };
        if border.alpha != alpha {
            border.alpha = alpha;
        }
    };
    let mut seen = bevy::platform::collections::HashSet::new();
    for view in &list {
        seen.insert(view.entity);
        let tone = view.block_color();
        if let Some(&block) = runtime.blocks.get(&view.entity) {
            if let Ok(mut block) = q_block.get_mut(block) {
                if block.tone != tone {
                    block.tone = tone;
                }
            }
        }
        let Some(&blip) = runtime.blips.get(&view.entity) else {
            let id = spawn_hull_blip(&mut commands, viewport, view, &icons);
            runtime.blips.insert(view.entity, id);
            continue;
        };
        // A just-spawned blip is not queryable until the command flush, so its
        // updates simply wait a frame.
        let Ok((mut node, mut visibility, mut border, children)) = q_blip.get_mut(blip) else {
            continue;
        };
        sync_badge(
            &mut node,
            &mut visibility,
            &mut border,
            view.local.translation,
            aimed == Some(view.entity),
            runtime.selected == Some(view.entity),
        );
        let status = view.pip_color();
        let (tint, ring) = badge_paint(SectionIconType::of(view.kind), status);
        for child in children.iter() {
            if let Ok((mut pip, mut border)) = q_pip.get_mut(child) {
                if pip.color != status {
                    pip.color = status;
                }
                if border.alpha != ring {
                    border.alpha = ring;
                }
            }
            if let Ok(mut icon) = q_icon.get_mut(child) {
                if icon.color != tint {
                    icon.color = tint;
                }
            }
        }
    }

    let stale: Vec<Entity> = runtime
        .blips
        .keys()
        .copied()
        .filter(|s| !seen.contains(s))
        .collect();
    for section in stale {
        if let Some(blip) = runtime.blips.remove(&section) {
            commands.entity(blip).try_despawn();
        }
    }

    for (block, lost) in &q_lost {
        let Some(&blip) = runtime.lost_blips.get(&block) else {
            let id = spawn_lost_blip(&mut commands, viewport, lost, &icons);
            runtime.lost_blips.insert(block, id);
            continue;
        };
        let Ok((mut node, mut visibility, mut border, _)) = q_blip.get_mut(blip) else {
            continue;
        };
        sync_badge(
            &mut node,
            &mut visibility,
            &mut border,
            lost.local.translation,
            false,
            runtime.selected_lost.as_deref() == Some(lost.section.as_str()),
        );
    }
    runtime.lost_blips.retain(|block, blip| {
        let keep = q_lost.contains(*block);
        if !keep {
            commands.entity(*blip).try_despawn();
        }
        keep
    });
}

pub(crate) const HULL_BLIP_PX: f32 = 24.0;
pub(crate) const HULL_BLIP_BORDER_PX: f32 = 2.0;

/// Where the label starts, measured from the badge's PADDING edge - which is
/// where an absolutely-positioned child's `left` is measured from, i.e. already
/// inside the badge's border. Offsetting by the border width lands the label
/// exactly on the badge's outer right edge, so badge and label are one
/// unbroken hit target.
pub(crate) const HULL_LABEL_LEFT_PX: f32 = HULL_BLIP_PX - HULL_BLIP_BORDER_PX;
/// Fraction of the collider a block's body fills; the remainder is the gap to
/// its neighbours that the bright outline frames.
pub const HULL_BLOCK_FILL_SCALE: f32 = 0.86;

pub(crate) fn spawn_hull_blip(
    commands: &mut Commands,
    viewport: Entity,
    view: &HullSectionView,
    icons: &InterfaceIcons,
) -> Entity {
    spawn_badge(
        commands,
        viewport,
        icons,
        (
            HullBlip {
                section: view.entity,
            },
            Name::new(section_badge_name(&view.code)),
        ),
        SectionIconType::of(view.kind),
        &view.code,
        view.pip_color(),
    )
}

/// The name of the badge of live section `code`: `HullSection-HULL-3`.
pub(super) fn section_badge_name(code: &str) -> String {
    format!("HullSection-{code}")
}

/// The name of the badge of lost section `code`: `HullLost-HULL-3`.
pub(super) fn lost_badge_name(code: &str) -> String {
    format!("HullLost-{code}")
}

/// The badge of a lost section, see [`HullLostBlip`], named by
/// [`lost_badge_name`] so a walk can click it.
pub(super) fn spawn_lost_blip(
    commands: &mut Commands,
    viewport: Entity,
    lost: &HullLostBlock,
    icons: &InterfaceIcons,
) -> Entity {
    spawn_badge(
        commands,
        viewport,
        icons,
        (
            HullLostBlip {
                section: lost.section.clone(),
            },
            Name::new(lost_badge_name(&lost.code)),
        ),
        lost.family,
        &lost.code,
        UiColorType::Shadow,
    )
}

/// How a badge draws around its `pip` role: the family icon's tint and the
/// alpha of the pip's ring. A `Shadow` pip, a neutralized or lost section,
/// takes a light ring and drops the family colour, which is red on a weapon.
fn badge_paint(family: SectionIconType, pip: UiColorType) -> (UiColorType, f32) {
    if pip == UiColorType::Shadow {
        (UiColorType::TextSecondary, 0.7)
    } else {
        (family.color(), 0.0)
    }
}

/// A badge button over `viewport`: the `family` icon, a status pip in the `pip`
/// colour and the hidden `code` label.
fn spawn_badge(
    commands: &mut Commands,
    viewport: Entity,
    icons: &InterfaceIcons,
    marker: impl Bundle,
    family: SectionIconType,
    code: &str,
    pip: UiColorType,
) -> Entity {
    let (tint, ring) = badge_paint(family, pip);
    let badge = commands
        .spawn((
            marker,
            Button,
            // A press selects, or commits a held part, and each cues itself.
            ButtonCueType::Owned,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(HULL_BLIP_PX),
                height: Val::Px(HULL_BLIP_PX),
                border: UiRect::all(Val::Px(HULL_BLIP_BORDER_PX)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            // Hidden until the first projection places it.
            Visibility::Hidden,
            BackgroundColor(Color::NONE),
            ThemedFill::alpha(UiColorType::Background, 0.8),
            BorderColor::all(Color::NONE),
            ThemedBorder::alpha(UiColorType::Accent, 0.0),
            ThemedRadius::control(),
            children![icon_node(icons.section(family), tint, HULL_BLIP_PX - 6.0)],
        ))
        // Selection through `Activate` (fires on click or keyboard activation),
        // not `Interaction` polling (`rtt-ui-select-via-activate-not-interaction`).
        .observe(on_hull_blip_click)
        .id();

    // The fill draws inside the border only: the 7 px dot is the node less its
    // 1 px ring, which is clear unless the pip is dark.
    commands.spawn((
        HullStatusPip,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(-5.0),
            top: Val::Px(-5.0),
            width: Val::Px(9.0),
            height: Val::Px(9.0),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedFill::new(pip),
        BorderColor::all(Color::NONE),
        ThemedBorder::alpha(UiColorType::Highlight, ring),
        Pickable::IGNORE,
        ChildOf(badge),
    ));

    // The code label, hidden until this section is the selection
    // (`label_the_selected_section`). A child, so a click on it bubbles to the
    // badge `Button`.
    commands.spawn((
        HullBlipLabel,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(HULL_LABEL_LEFT_PX),
            top: Val::Px(HULL_BLIP_PX * 0.5 - 10.0),
            padding: view_label_pad(),
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedFill::alpha(UiColorType::Background, 0.8),
        ThemedRadius::control(),
        Visibility::Hidden,
        ChildOf(badge),
        children![text(code, TextRole::Body)],
    ));
    commands.entity(viewport).add_child(badge);
    badge
}

/// Show a section's code label only while it is the selection.
///
/// The carrier has 2081 sections. A label on each one is not a label layer, it
/// is a wall of overlapping text with the schematic somewhere behind it. Every
/// section keeps its clickable badge; the code appears where the panel is
/// already pointing.
pub(crate) fn label_the_selected_section(
    runtime: Res<HullRuntime>,
    q_blip: Query<(&HullBlip, &Children)>,
    q_lost: Query<(&HullLostBlip, &Children)>,
    mut q_label: Query<&mut Visibility, With<HullBlipLabel>>,
) {
    let live = q_blip
        .iter()
        .map(|(blip, children)| (runtime.selected == Some(blip.section), children));
    let lost = q_lost.iter().map(|(blip, children)| {
        let picked = runtime.selected_lost.as_deref() == Some(blip.section.as_str());
        (picked, children)
    });
    for (selected, children) in live.chain(lost) {
        for child in children.iter() {
            let Ok(mut visibility) = q_label.get_mut(child) else {
                continue;
            };
            visibility.set_if_neq(if selected {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}

/// Pick the lost design section `section` in place of any live selection, with
/// one click if the pick changes.
pub(super) fn pick_lost_section(
    runtime: &mut HullRuntime,
    section: &str,
    bank: Option<&SoundBank<UiSfx>>,
    commands: &mut Commands,
) {
    if runtime.selected.is_none() && runtime.selected_lost.as_deref() == Some(section) {
        return;
    }
    runtime.selected = None;
    runtime.selected_lost = Some(section.to_string());
    play_menu_select(commands, bank);
}

/// Select a live or lost section when its blip is activated, with one click if
/// the selection changes.
pub(crate) fn on_hull_blip_click(
    activate: On<Activate>,
    q_blip: Query<&HullBlip>,
    q_lost: Query<&HullLostBlip>,
    preview: Res<HullPlacementPreview>,
    held: Res<HeldPart>,
    mut runtime: ResMut<HullRuntime>,
    mut adds: MessageWriter<SectionAddCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    // The badge's button stops the click, so the view's observer never sees
    // it. With a part in hand the click places it, as on the view, and does
    // not move the selection.
    if held.0.is_some() {
        commit_placement(&preview, &mut adds, bank.as_deref(), &mut commands);
        return;
    }
    if let Ok(blip) = q_blip.get(activate.entity) {
        if runtime.selected != Some(blip.section) {
            runtime.selected = Some(blip.section);
            play_menu_select(&mut commands, bank.as_deref());
        }
    }
    if let Ok(blip) = q_lost.get(activate.entity) {
        pick_lost_section(&mut runtime, &blip.section, bank.as_deref(), &mut commands);
    }
}

/// Frame the whole ship when Fit is clicked: ease the centre home and set the
/// radius that fits every section, live or lost, keeping the current angles.
pub(crate) fn on_hull_fit_button(
    _activate: On<Activate>,
    pause: Res<State<PauseStates>>,
    runtime: Res<HullRuntime>,
    sections: HullSections,
    mut q_camera: Query<&mut HullOrbit, With<HullCameraMarker>>,
    q_lost: Query<&HullLostBlock>,
) {
    if *pause.get() != PauseStates::Interface {
        return;
    }
    let Ok(mut orbit) = q_camera.single_mut() else {
        return;
    };
    let (_, radius) = hull_framing(&framing_boxes(&sections.collect(), &q_lost));
    orbit.radius = radius;
    orbit.center_target = orbit.center_home;
    orbit.centered_on = runtime.pick();
}

/// Restore the default view when Reset is clicked, the same reframe as the
/// `viewer_reframe` key.
pub(crate) fn on_hull_reset_button(
    _activate: On<Activate>,
    pause: Res<State<PauseStates>>,
    runtime: Res<HullRuntime>,
    sections: HullSections,
    mut q_camera: Query<&mut HullOrbit, With<HullCameraMarker>>,
    q_lost: Query<&HullLostBlock>,
) {
    if *pause.get() != PauseStates::Interface {
        return;
    }
    if let Ok(mut orbit) = q_camera.single_mut() {
        let (_, radius) = hull_framing(&framing_boxes(&sections.collect(), &q_lost));
        reset_hull_orbit(&mut orbit, radius, runtime.pick());
    }
}

/// Re-frame the whole ship as the pane opened: restore the default angles and
/// the `radius` that fits every section, live or lost, and retarget the centre
/// home.
/// Consuming the current pick (`centered_on = pick`)
/// makes the reframe STICK - `hull_input` will not chase the still-picked
/// section back.
fn reset_hull_orbit(orbit: &mut HullOrbit, radius: f32, pick: Option<HullPickType>) {
    orbit.theta = HULL_THETA_DEFAULT;
    orbit.phi = HULL_PHI_DEFAULT;
    orbit.radius = radius;
    orbit.center_target = orbit.center_home;
    orbit.centered_on = pick;
}

/// Raise a Repair on the selected section when the panel button is clicked, unless
/// the panel marked repair disabled for it. Same seam as the `P` key.
pub(crate) fn on_hull_repair_button(
    _activate: On<Activate>,
    pause: Res<State<PauseStates>>,
    runtime: Res<HullRuntime>,
    mut presses: MessageWriter<SectionRecoveryCommand>,
    q_ids: Query<&EntityId, With<SectionMarker>>,
) {
    if *pause.get() != PauseStates::Interface
        || !runtime.panel_repair_enabled
        || runtime.repair_target != runtime.selected
    {
        return;
    }
    let section = runtime.selected.and_then(|target| q_ids.get(target).ok());
    if let (Some(section), Some(plates)) = (section, runtime.requested_plates) {
        presses.write(SectionRecoveryCommand {
            section: section.0.clone(),
            ask: RecoveryAskType::Repair { plates },
        });
    }
}

/// Take the repair amount row's moves as the draft: the field, the slider,
/// the wheel and Max all land here once per move.
pub(crate) fn on_hull_repair_amount(changed: On<AmountChanged>, mut runtime: ResMut<HullRuntime>) {
    runtime.requested_plates = Some(changed.value);
}

/// Arm a rebind capture on the selected section when the panel button is
/// clicked, unless the panel hid Rebind for it.
pub(crate) fn on_hull_rebind_button(
    _activate: On<Activate>,
    pause: Res<State<PauseStates>>,
    mut runtime: ResMut<HullRuntime>,
) {
    if *pause.get() != PauseStates::Interface || !runtime.panel_rebind_enabled {
        return;
    }
    runtime.rebinding = runtime.selected;
    runtime.rebind_awaiting_release = runtime.rebinding.is_some();
    runtime.rebind_refused = None;
}

/// Fill the rebind banner while a capture is armed: `Bind` and the section,
/// the keys that end it, and the tag of a refused source.
#[expect(
    clippy::type_complexity,
    reason = "the banner row, its text, its thruster key and its refusal tag"
)]
pub(crate) fn update_hull_rebind_prompt(
    runtime: Res<HullRuntime>,
    sections: HullSections,
    mut q_row: Query<
        (&HullPanelField, &mut Node),
        (
            Without<Text>,
            Without<HullRebindDriveKey>,
            Without<HullRebindRefusal>,
        ),
    >,
    mut q_text: Query<(&HullPanelField, &mut Text)>,
    mut q_key: Query<&mut Node, (With<HullRebindDriveKey>, Without<HullRebindRefusal>)>,
    mut q_refusal: Query<(&HullRebindRefusal, &mut Node), Without<HullRebindDriveKey>>,
) {
    if !runtime.active {
        return;
    }
    let armed = runtime
        .rebinding
        .and_then(|target| sections.collect().into_iter().find(|v| v.entity == target));
    let show = |node: &mut Node, shown: bool| {
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    };
    for (field, mut node) in &mut q_row {
        if *field == HullPanelField::RebindPrompt {
            show(&mut node, armed.is_some());
        }
    }
    let Some(view) = armed else {
        return;
    };
    let label = format!("Bind {}", view.code);
    for (field, mut text) in &mut q_text {
        if *field == HullPanelField::RebindPrompt && text.0 != label {
            text.0.clone_from(&label);
        }
    }
    // Backspace is the thruster's way back to the Main Drive
    // (`apply_hull_rebind`).
    for mut node in &mut q_key {
        show(&mut node, view.kind == SectionClass::Thruster);
    }
    for (refusal, mut node) in &mut q_refusal {
        show(&mut node, runtime.rebind_refused == Some(refusal.0));
    }
}

pub(crate) fn mate_edges_mesh(views: &[HullSectionView]) -> Option<Mesh> {
    let placed: Vec<_> = views
        .iter()
        .map(|view| PlacedSectionLinkPoints {
            position: view.local.translation,
            rotation: view.local.rotation,
            link_points: &view.link_points,
        })
        .collect();
    let mates = derive_link_point_graph(&placed).ok()?;
    let edges: BTreeSet<_> = mates
        .into_iter()
        .map(|mate| {
            let a = mate.a.section_index;
            let b = mate.b.section_index;
            (a.min(b), a.max(b))
        })
        .collect();
    if edges.is_empty() {
        return None;
    }
    let positions: Vec<[f32; 3]> = edges
        .into_iter()
        .flat_map(|(a, b)| {
            [
                views[a].local.translation.to_array(),
                views[b].local.translation.to_array(),
            ]
        })
        .collect();
    let count = positions.len();
    Some(
        Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; count]),
    )
}

/// A `LineList` mesh of a unit cuboid's 12 edges (corners at +/-0.5, no face
/// diagonals), so a block can carry a crisp box outline instead of merging into
/// its neighbours. NORMAL and UV attributes are filled with placeholders: the
/// outline material is `unlit` and ignores them, but the mesh pipeline still
/// binds those vertex attributes.
pub fn cuboid_edges() -> Mesh {
    let c = 0.5;
    let corners = [
        Vec3::new(-c, -c, -c),
        Vec3::new(c, -c, -c),
        Vec3::new(c, c, -c),
        Vec3::new(-c, c, -c),
        Vec3::new(-c, -c, c),
        Vec3::new(c, -c, c),
        Vec3::new(c, c, c),
        Vec3::new(-c, c, c),
    ];
    // Four edges per end face + four connectors = the 12 cuboid edges.
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let positions: Vec<[f32; 3]> = edges
        .iter()
        .flat_map(|&(a, b)| [corners[a].to_array(), corners[b].to_array()])
        .collect();
    let count = positions.len();
    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; count])
}

/// The dash, the gap and the fewest dashes of an edge of a lost block's
/// outline, in cells: the broken edge reads where the dark fill blends with the
/// ground, and fine dashes, three at least, do not read as corner brackets.
const HULL_LOST_DASH: f32 = 0.12;
const HULL_LOST_GAP: f32 = 0.08;
const HULL_LOST_DASHES_MIN: f32 = 3.0;

/// [`cuboid_edges`] with each edge cut into a whole number of dashes, one at
/// each end. The count follows the edge's length on a block of `full` size, in
/// cells, and the dash and gap stretch to fill it.
fn dashed_cuboid_edges(full: Vec3) -> Mesh {
    let mut mesh = cuboid_edges();
    let ends = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(VertexAttributeValues::as_float3)
        .expect("cuboid_edges has positions");
    let mut positions = Vec::new();
    for edge in ends.chunks_exact(2) {
        let (from, to) = (Vec3::from(edge[0]), Vec3::from(edge[1]));
        let length = ((to - from) * full).length();
        let dashes = ((length + HULL_LOST_GAP) / (HULL_LOST_DASH + HULL_LOST_GAP))
            .round()
            .max(HULL_LOST_DASHES_MIN);
        // The share of the edge that one cell of the pattern takes.
        let cell = 1.0 / (dashes * HULL_LOST_DASH + (dashes - 1.0) * HULL_LOST_GAP);
        for dash in 0..dashes as u32 {
            let start = dash as f32 * (HULL_LOST_DASH + HULL_LOST_GAP) * cell;
            positions.push(from.lerp(to, start).to_array());
            positions.push(from.lerp(to, start + HULL_LOST_DASH * cell).to_array());
        }
    }
    let count = positions.len();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; count]);
    mesh
}
