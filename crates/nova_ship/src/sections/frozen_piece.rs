//! Freeze and thaw of a detached section piece: the wreck that comes off a
//! section when it dies, and what it looks like when a save brings it back.
//!
//! A detached piece keeps its own health pool and the art it already wore.
//! A freeze walks that art tree and classifies every
//! node into a durable record; a thaw rebuilds the same tree through the same
//! builders a live section uses, so a resumed piece looks exactly like the
//! one that was saved.

use avian3d::prelude::{
    AngularVelocity, CenterOfMass, LinearVelocity, NoAutoCenterOfMass, RigidBody,
};
use bevy::{platform::collections::HashMap, prelude::*, world_serialization::WorldInstanceReady};
use bevy_hanabi::ParticleEffect;
use nova_gameplay::prelude::{
    default_detached_piece_health, AssetRef, ChunkGrace, DetachedPieceMarker, FrozenPhysicsBody,
    GravityAffected, Health, TransientFreezeFault,
};

use crate::sections::{
    damage_cracks::{mark_wreck_cracks, mesh_wears_cracks},
    prelude::{
        DecorTintType, PlaceholderArt, PlaceholderArtMarker, PlaceholderArtType, SectionCollider,
        SectionFixture, ShellShape, ShipDecorMarker, ShipStyle, ThrusterExhaustConfig,
    },
    shell_skin::{ShipSkinMarker, SkinSurfaceMarker},
    skin_decor::DecorColliderSize,
};

/// `FrozenDetachedPiece`, `FrozenArtNode`, `FrozenArtType`,
/// `DetachedPieceSource`, `freeze_detached_piece`, and `thaw_detached_piece`.
pub mod prelude {
    pub use super::{
        freeze_detached_piece, thaw_detached_piece, DetachedPieceSource, FrozenArtNode,
        FrozenArtType, FrozenDetachedPiece,
    };
}

/// A detached piece's durable state: its physics pose and drift, its
/// collider, how long until its grace period ends (if it has not already),
/// the style it wears, and every art node it carries.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenDetachedPiece {
    name: String,
    translation: Vec3,
    rotation: Quat,
    /// The scale its world pose decomposed to when it broke off, a hair off
    /// 1.0 on some axes: the live collider is built with it.
    #[cfg_attr(feature = "serde", serde(default = "unit_scale"))]
    scale: Vec3,
    linear: Vec3,
    angular: Vec3,
    center_of_mass: Vec3,
    collider: SectionCollider,
    #[cfg_attr(feature = "serde", serde(default = "default_detached_piece_health"))]
    health: Health,
    grace: Option<f32>,
    /// Its body state past pose and velocity. `None` in a save from before
    /// pieces kept it: avian then weighs the piece fresh.
    #[cfg_attr(feature = "serde", serde(default))]
    physics: Option<FrozenPhysicsBody>,
    style: ShipStyle,
    nodes: Vec<FrozenArtNode>,
}

/// The scale of a piece in a save from before pieces kept it.
#[cfg(feature = "serde")]
fn unit_scale() -> Vec3 {
    Vec3::ONE
}

impl FrozenDetachedPiece {
    /// Whether a thaw needs the stand-in art of sections that author no mesh.
    pub fn needs_placeholder_art(&self) -> bool {
        self.nodes
            .iter()
            .any(|node| matches!(node.art, FrozenArtType::Placeholder { .. }))
    }

    /// The look this piece wears: its style and faction palette. A caller
    /// checks the saved ids against its loaded catalog before a thaw, so a
    /// miss can be refused early instead of surfacing as a thaw-time panic.
    pub fn style(&self) -> &ShipStyle {
        &self.style
    }

    /// The asset path of every scene and decoration node, in node order: the
    /// files a thaw loads by path. A Load checks they still exist before a
    /// thaw.
    pub fn asset_paths(&self) -> impl Iterator<Item = &str> {
        self.nodes.iter().filter_map(|node| match &node.art {
            FrozenArtType::Scene { asset, .. } | FrozenArtType::Decor { asset, .. } => {
                Some(asset.as_str())
            }
            FrozenArtType::Group
            | FrozenArtType::Placeholder { .. }
            | FrozenArtType::SkinPlate(_)
            | FrozenArtType::Exhaust(_)
            | FrozenArtType::Light { .. } => None,
        })
    }

    /// The saved world translation of the piece's body, so a Load can check
    /// the thawed body against its record.
    pub fn translation(&self) -> Vec3 {
        self.translation
    }

    /// Rejects a record a thaw cannot act on safely: a non-finite pose,
    /// drift, or center of mass; a grace that is not finite and not negative;
    /// a node whose parent comes after it; a non-finite node transform; or a
    /// non-finite light value. Every fault names the field or node at fault
    /// in plain words.
    ///
    /// # Errors
    ///
    /// The first fault found, as a plain-words message.
    pub fn validate(&self) -> Result<(), String> {
        for (field, value) in [
            ("translation", self.translation),
            ("scale", self.scale),
            ("linear", self.linear),
            ("angular", self.angular),
            ("center_of_mass", self.center_of_mass),
        ] {
            if !value.is_finite() {
                return Err(format!(
                    "a detached piece's {field} is {value}, which is not finite"
                ));
            }
        }
        if !self.rotation.is_finite() {
            return Err(format!(
                "a detached piece's rotation is {:?}, which is not finite",
                self.rotation
            ));
        }
        let Health { current, max } = self.health;
        if !current.is_finite() || !max.is_finite() || current <= 0.0 || current > max {
            return Err(format!(
                "a detached piece has invalid integrity {current}/{max}"
            ));
        }
        if let Some(grace) = self.grace {
            if !grace.is_finite() || grace < 0.0 {
                return Err(format!(
                    "a detached piece's grace remaining is {grace}, which is not finite and not negative"
                ));
            }
        }
        for (index, node) in self.nodes.iter().enumerate() {
            if let Some(parent) = node.parent {
                if parent as usize >= index {
                    return Err(format!(
                        "a detached piece's node {index} names the parent {parent}, which comes after it"
                    ));
                }
            }
            if !node.transform.translation.is_finite()
                || !node.transform.rotation.is_finite()
                || !node.transform.scale.is_finite()
            {
                return Err(format!(
                    "a detached piece's node {index} has a transform that is not finite"
                ));
            }
            if let FrozenArtType::Light {
                intensity,
                range,
                radius,
                ..
            } = &node.art
            {
                for (field, value) in [
                    ("intensity", *intensity),
                    ("range", *range),
                    ("radius", *radius),
                ] {
                    if !value.is_finite() {
                        return Err(format!(
                            "a detached piece's node {index} has a light {field} of {value}, which is not finite"
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

/// One node of a piece's art tree: where it sits (relative to its parent),
/// whether it is drawn, and what it is.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenArtNode {
    /// The index of this node's parent in the piece's own node list, or
    /// `None` for a node that sits directly under the piece root. Always
    /// less than this node's own index: a parent is always recorded before
    /// its children.
    parent: Option<u32>,
    name: Option<String>,
    transform: Transform,
    #[cfg_attr(feature = "serde", serde(with = "visibility_serde"))]
    visibility: Visibility,
    art: FrozenArtType,
}

/// `Visibility` has no serde form of its own; a record writes its variant
/// name.
#[cfg(feature = "serde")]
mod visibility_serde {
    use bevy::prelude::Visibility;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[serde(remote = "Visibility")]
    enum VisibilityDef {
        Inherited,
        Hidden,
        Visible,
    }

    pub(super) fn serialize<S: Serializer>(
        visibility: &Visibility,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        VisibilityDef::serialize(visibility, serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Visibility, D::Error> {
        VisibilityDef::deserialize(deserializer)
    }
}

/// What one art node draws.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FrozenArtType {
    /// A plain transform node: a turret joint, a torpedo body or spawner, or
    /// any other wrapper that draws nothing on its own.
    Group,
    /// A gltf scene. `poses` holds the local transform of every named
    /// descendant the scene spawns, keyed by its name path from the scene
    /// root (same-named siblings get an index suffix), so a door or arm that
    /// had moved off its authored rest pose comes back the same way.
    /// `cracked` is true when the scene was already showing section cracks
    /// at the moment it froze.
    Scene {
        /// The scene's authored asset path.
        asset: String,
        /// Whether the scene already wore section cracks when it froze.
        cracked: bool,
        /// Every named descendant's local transform, keyed by its name path.
        poses: Vec<(Vec<String>, Transform)>,
    },
    /// A stand-in mesh, drawn when a section authors no render mesh of its
    /// own.
    Placeholder {
        /// Which stand-in it is.
        art: PlaceholderArtType,
        /// Whether it wore section cracks, or was about to, when it froze.
        cracked: bool,
    },
    /// A hull skin plate, re-hung from its shape and the piece's style.
    SkinPlate(ShellShape),
    /// A piece of decoration, by its authored asset path.
    Decor {
        /// The decoration's authored asset path.
        asset: String,
        /// What its key slots take.
        tint: DecorTintType,
    },
    /// A thruster's exhaust cone. Its inner cone is rebuilt by the same
    /// observer that built it the first time, so only the outer config is
    /// saved. A piece has no drive above it, so the thaw ends with no cone:
    /// `thruster_shader_update_system` despawns both on the next frame.
    Exhaust(ThrusterExhaustConfig),
    /// A point light: a railgun's charge glow.
    Light {
        /// The light's color.
        color: Color,
        /// The light's intensity.
        intensity: f32,
        /// The light's range.
        range: f32,
        /// The light's radius.
        radius: f32,
    },
}

/// What a dying section's body carried that dies WITH it: the inputs a
/// resumed piece needs but cannot read off its own tree, because the section
/// that authored them is gone by the time anything saves the piece.
///
/// Stamped once, at detach, by [`stamp_detached_piece_source`], while the
/// dying section is still alive to read.
#[derive(Component, Clone, Debug)]
pub struct DetachedPieceSource {
    collider: SectionCollider,
}

/// Copies a dying section's [`SectionCollider`] and [`ShipStyle`] onto the
/// piece that just detached from it, while the section is still alive to
/// read - the piece spawn is queued before the section's own despawn, so
/// both run in the same command flush.
///
/// A no-op when the piece already carries [`DetachedPieceSource`] (a resumed
/// piece stamps its own, directly, and inserts this marker only to keep the
/// piece's own shape consistent with a live one) or when the named source no
/// longer exists (same reason, covering `Entity::PLACEHOLDER`).
pub(crate) fn stamp_detached_piece_source(
    add: On<Add<DetachedPieceMarker>>,
    q_marker: Query<&DetachedPieceMarker>,
    q_stamped: Query<&DetachedPieceSource>,
    q_collider: Query<&SectionCollider>,
    q_child_of: Query<&ChildOf>,
    q_style: Query<&ShipStyle>,
    q_children: Query<&Children>,
    q_decor: Query<(), With<DecorColliderSize>>,
    mut commands: Commands,
) {
    let piece = add.entity;
    if q_stamped.get(piece).is_ok() {
        return;
    }
    let Ok(DetachedPieceMarker(source)) = q_marker.get(piece) else {
        return;
    };
    let Ok(collider) = q_collider.get(*source) else {
        return;
    };
    let style = worn_detached_style(*source, &q_child_of, &q_style);
    commands.entity(piece).insert((
        DetachedPieceSource {
            collider: *collider,
        },
        style,
    ));
    // The size of a collider the detach takes off the decoration.
    for node in q_children.iter_descendants(*source) {
        if q_decor.contains(node) {
            commands.entity(node).try_remove::<DecorColliderSize>();
        }
    }
}

/// The look the ship a detached section's body sat on wears, found by
/// walking its ancestors, the same way a skin plate finds the look it is
/// dressed in; the undressed look when no ancestor wears one.
fn worn_detached_style(
    entity: Entity,
    q_child_of: &Query<&ChildOf>,
    q_style: &Query<&ShipStyle>,
) -> ShipStyle {
    let mut current = entity;
    loop {
        if let Ok(style) = q_style.get(current) {
            return style.clone();
        }
        let Ok(ChildOf(parent)) = q_child_of.get(current) else {
            return ShipStyle::default();
        };
        current = *parent;
    }
}

/// Captures `piece`'s durable physics state and every art node it carries.
///
/// # Panics
///
/// Fails loudly, naming the entity, node, or component at fault: `piece`
/// carries no [`DetachedPieceSource`] (every live piece is stamped the
/// instant it detaches, so a missing stamp means this is not a detached
/// piece); an art node this module cannot classify; a scene node whose
/// handle names no asset path; or a mesh or material with no
/// [`PlaceholderArtMarker`].
///
/// # Errors
///
/// Never returns [`TransientFreezeFault::Unsettled`]: a detached piece has no
/// multi-frame destruction process of its own left to finish. The `Result`
/// shape matches every other transient freeze.
pub fn freeze_detached_piece(
    world: &World,
    piece: Entity,
) -> Result<FrozenDetachedPiece, TransientFreezeFault> {
    let Some(name) = world.get::<Name>(piece) else {
        panic!("freeze_detached_piece: piece {piece:?} carries no Name");
    };
    let Some(transform) = world.get::<Transform>(piece) else {
        panic!("freeze_detached_piece: piece {piece:?} carries no Transform");
    };
    let Some(LinearVelocity(linear)) = world.get::<LinearVelocity>(piece) else {
        panic!("freeze_detached_piece: piece {piece:?} carries no LinearVelocity");
    };
    let Some(AngularVelocity(angular)) = world.get::<AngularVelocity>(piece) else {
        panic!("freeze_detached_piece: piece {piece:?} carries no AngularVelocity");
    };
    let Some(CenterOfMass(center_of_mass)) = world.get::<CenterOfMass>(piece) else {
        panic!("freeze_detached_piece: piece {piece:?} carries no CenterOfMass");
    };
    let Some(source) = world.get::<DetachedPieceSource>(piece) else {
        panic!("freeze_detached_piece: piece {piece:?} carries no DetachedPieceSource");
    };
    let grace = world.get::<ChunkGrace>(piece).map(ChunkGrace::remaining);

    let mut nodes = Vec::new();
    collect_art_nodes(world, piece, None, &mut nodes);

    Ok(FrozenDetachedPiece {
        name: name.as_str().to_string(),
        translation: transform.translation,
        rotation: transform.rotation,
        scale: transform.scale,
        linear: *linear,
        angular: *angular,
        center_of_mass: *center_of_mass,
        collider: source.collider,
        health: world.get::<Health>(piece).cloned().expect("piece health"),
        grace,
        physics: FrozenPhysicsBody::of(world.entity(piece)),
        style: world.get::<ShipStyle>(piece).cloned().unwrap_or_default(),
        nodes,
    })
}

/// Walks every direct child of `parent` (a piece root or an art node),
/// skipping a [`ParticleEffect`] entirely and a [`SkinSurfaceMarker`] (a skin
/// plate's own re-derived render mesh), and appends one [`FrozenArtNode`] per
/// surviving child in depth-first, parent-before-child order.
fn collect_art_nodes(
    world: &World,
    parent: Entity,
    parent_index: Option<u32>,
    out: &mut Vec<FrozenArtNode>,
) {
    let Some(children) = world.get::<Children>(parent) else {
        return;
    };
    for child in children.iter() {
        if world.get::<ParticleEffect>(child).is_some() {
            continue;
        }
        if world.get::<SkinSurfaceMarker>(child).is_some() {
            continue;
        }
        let art = classify_art_node(world, child);
        let recurse = !matches!(
            art,
            FrozenArtType::Scene { .. } | FrozenArtType::Decor { .. } | FrozenArtType::Exhaust(_)
        );
        let transform = world.get::<Transform>(child).copied().unwrap_or_default();
        let visibility = world.get::<Visibility>(child).copied().unwrap_or_default();
        let name = world
            .get::<Name>(child)
            .map(|name| name.as_str().to_string());
        let my_index = out.len() as u32;
        out.push(FrozenArtNode {
            parent: parent_index,
            name,
            transform,
            visibility,
            art,
        });
        if recurse {
            collect_art_nodes(world, child, Some(my_index), out);
        }
    }
}

/// Classifies one art node, in the fixed order every node is checked against:
/// decoration, skin plate, thruster exhaust, point light, gltf scene, then a
/// [`PlaceholderArtMarker`]. A node that is none of these and draws nothing
/// is a plain [`FrozenArtType::Group`].
fn classify_art_node(world: &World, node: Entity) -> FrozenArtType {
    if let Some(ShipDecorMarker { model, tint }) = world.get::<ShipDecorMarker>(node) {
        let Some(path) = model.path() else {
            panic!(
                "freeze_detached_piece: decor node {node:?} names a resolved handle, not an \
                 authored path, and cannot be saved"
            );
        };
        return FrozenArtType::Decor {
            asset: path.to_string(),
            tint: *tint,
        };
    }
    if let Some(ShipSkinMarker(shape)) = world.get::<ShipSkinMarker>(node) {
        return FrozenArtType::SkinPlate(*shape);
    }
    if let Some(exhaust) = world.get::<ThrusterExhaustConfig>(node) {
        return FrozenArtType::Exhaust(exhaust.clone());
    }
    if let Some(light) = world.get::<PointLight>(node) {
        return FrozenArtType::Light {
            color: light.color,
            intensity: light.intensity,
            range: light.range,
            radius: light.radius,
        };
    }
    if let Some(WorldAssetRoot(handle)) = world.get::<WorldAssetRoot>(node) {
        let asset_server = world.resource::<AssetServer>();
        let Some(path) = asset_server.get_path(handle.id()) else {
            panic!(
                "freeze_detached_piece: scene node {node:?} carries a WorldAssetRoot handle with \
                 no authored path, and cannot be saved"
            );
        };
        let mut poses = Vec::new();
        collect_scene_poses(world, node, &mut Vec::new(), &mut poses);
        let cracked = any_descendant_cracked(world, node);
        return FrozenArtType::Scene {
            asset: path.to_string(),
            cracked,
            poses,
        };
    }
    if let Some(&PlaceholderArtMarker(art)) = world.get::<PlaceholderArtMarker>(node) {
        return FrozenArtType::Placeholder {
            art,
            cracked: mesh_wears_cracks(world, node),
        };
    }
    if world.get::<Mesh3d>(node).is_some()
        || world
            .get::<MeshMaterial3d<StandardMaterial>>(node)
            .is_some()
    {
        panic!("freeze_detached_piece: node {node:?} draws a mesh no saved art type names");
    }
    FrozenArtType::Group
}

/// True when any descendant of `root` (a scene node) wears section cracks or
/// is about to (see [`mesh_wears_cracks`]), so the thaw must burn the scene
/// back to the same look.
fn any_descendant_cracked(world: &World, root: Entity) -> bool {
    let Some(children) = world.get::<Children>(root) else {
        return false;
    };
    for child in children.iter() {
        if mesh_wears_cracks(world, child) || any_descendant_cracked(world, child) {
            return true;
        }
    }
    false
}

/// Builds the name-path label of one child among `children`: its own `Name`
/// when no sibling shares it, or `"name#index"` when one or more do, counted
/// in child order. Shared by the freeze-side walk and the thaw-side lookup,
/// so both agree on the same key for the same node.
fn labelled_children<'a>(
    children: &'a Children,
    q_name: impl Fn(Entity) -> Option<&'a Name>,
) -> Vec<(Entity, String)> {
    let mut counts: HashMap<&str, u32> = HashMap::new();
    for child in children.iter() {
        if let Some(name) = q_name(child) {
            *counts.entry(name.as_str()).or_insert(0) += 1;
        }
    }
    let mut seen: HashMap<&str, u32> = HashMap::new();
    let mut labelled = Vec::new();
    for child in children.iter() {
        let Some(name) = q_name(child) else {
            continue;
        };
        let total = counts[name.as_str()];
        let label = if total > 1 {
            let index = seen.entry(name.as_str()).or_insert(0);
            let label = format!("{}#{}", name.as_str(), index);
            *index += 1;
            label
        } else {
            name.as_str().to_string()
        };
        labelled.push((child, label));
    }
    labelled
}

/// Captures every named descendant's local `Transform` under `root` (a scene
/// node), keyed by its name path from `root`. A descendant with no `Name`,
/// and everything under it, is skipped: there is no path to key it by.
fn collect_scene_poses(
    world: &World,
    parent: Entity,
    prefix: &mut Vec<String>,
    out: &mut Vec<(Vec<String>, Transform)>,
) {
    let Some(children) = world.get::<Children>(parent) else {
        return;
    };
    for (child, label) in labelled_children(children, |entity| world.get::<Name>(entity)) {
        prefix.push(label);
        if let Some(transform) = world.get::<Transform>(child) {
            out.push((prefix.clone(), *transform));
        }
        collect_scene_poses(world, child, prefix, out);
        prefix.pop();
    }
}

/// Resolves a name-path `path` (as [`collect_scene_poses`] built it) down
/// from `root` against a freshly spawned scene, re-deriving the same
/// same-named-sibling index suffix.
fn resolve_scene_path(
    root: Entity,
    path: &[String],
    q_children: &Query<&Children>,
    q_name: &Query<&Name>,
) -> Option<Entity> {
    let mut current = root;
    for label in path {
        let children = q_children.get(current).ok()?;
        let labelled = labelled_children(children, |entity| q_name.get(entity).ok());
        current = labelled
            .into_iter()
            .find(|(_, candidate)| candidate == label)
            .map(|(entity, _)| entity)?;
    }
    Some(current)
}

/// Re-applies a resumed scene's saved node poses once its instance is ready,
/// and, if the scene was cracked when it froze, marks every one of its
/// meshes as wreck art so grading burns it back to the same look instead of
/// reading it as pristine.
///
/// A `WorldInstanceReady` whose entity carries no [`ResumedScenePoses`] is
/// some other scene entirely, and is left alone.
pub(crate) fn apply_resumed_scene_poses(
    ready: On<WorldInstanceReady>,
    q_pending: Query<&ResumedScenePoses>,
    q_children: Query<&Children>,
    q_name: Query<&Name>,
    mut q_transform: Query<&mut Transform>,
    q_mesh: Query<(), With<MeshMaterial3d<StandardMaterial>>>,
    mut commands: Commands,
) {
    let Ok(ResumedScenePoses(poses, cracked)) = q_pending.get(ready.entity) else {
        return;
    };
    for (path, pose) in poses {
        if let Some(node) = resolve_scene_path(ready.entity, path, &q_children, &q_name) {
            if let Ok(mut transform) = q_transform.get_mut(node) {
                *transform = *pose;
            }
        }
    }
    if *cracked {
        for descendant in q_children.iter_descendants(ready.entity) {
            if q_mesh.get(descendant).is_ok() {
                mark_wreck_cracks(&mut commands, descendant);
            }
        }
    }
    commands.entity(ready.entity).remove::<ResumedScenePoses>();
}

/// Marks a thawed scene node for [`apply_resumed_scene_poses`] to finish once
/// its `WorldInstanceReady` fires: the poses it must write back, and whether
/// to burn its meshes to wreck art.
#[derive(Component)]
pub(crate) struct ResumedScenePoses(Vec<(Vec<String>, Transform)>, bool);

/// Rebuilds a detached piece from `record`: its root's physics state, and
/// every art node, in parent-before-child order. Plates and decorations carry
/// the markers they wore, so the render observers that dress a live ship dress
/// them, in the [`ShipStyle`] on the root, and the next save finds them.
///
/// No `lifetime` argument: the caller inserts `resumed_lifetime` on the
/// returned entity afterward, as it does for every other resumed transient.
///
/// # Panics
///
/// `placeholder` is `None` while [`FrozenDetachedPiece::needs_placeholder_art`]
/// holds: a caller checks that before any transient thaw runs.
pub fn thaw_detached_piece(
    commands: &mut Commands,
    asset_server: &AssetServer,
    placeholder: Option<&PlaceholderArt>,
    record: &FrozenDetachedPiece,
) -> Entity {
    // The health is in the spawn itself: a collider that lands on a body with
    // no health yet is never opted into collision events.
    let root = commands
        .spawn((
            DetachedPieceMarker(Entity::PLACEHOLDER),
            DetachedPieceSource {
                collider: record.collider,
            },
            record.style.clone(),
            Name::new(record.name.clone()),
            Transform::from_translation(record.translation)
                .with_rotation(record.rotation)
                .with_scale(record.scale),
            Visibility::Visible,
            CenterOfMass(record.center_of_mass),
            NoAutoCenterOfMass,
            LinearVelocity(record.linear),
            AngularVelocity(record.angular),
            record.health.clone(),
        ))
        .id();
    match record.grace {
        Some(remaining) => commands.entity(root).insert((
            RigidBody::Kinematic,
            ChunkGrace::resumed(record.collider.to_collider(), remaining),
        )),
        None => commands.entity(root).insert((
            RigidBody::Dynamic,
            record.collider.to_collider(),
            GravityAffected,
        )),
    };

    let mut spawned: Vec<Entity> = Vec::with_capacity(record.nodes.len());
    for node in &record.nodes {
        let parent = match node.parent {
            Some(index) => spawned[index as usize],
            None => root,
        };
        let entity = commands
            .spawn((node.transform, node.visibility, ChildOf(parent)))
            .id();
        if let Some(name) = &node.name {
            commands.entity(entity).insert(Name::new(name.clone()));
        }
        match &node.art {
            FrozenArtType::Group => {}
            FrozenArtType::Scene {
                asset,
                cracked,
                poses,
            } => {
                commands.entity(entity).insert((
                    WorldAssetRoot(asset_server.load(asset.clone())),
                    ResumedScenePoses(poses.clone(), *cracked),
                ));
            }
            FrozenArtType::Placeholder { art, cracked } => {
                let placeholder =
                    placeholder.expect("a caller checks the art a record needs before the thaw");
                commands.entity(entity).insert(placeholder.bundle(*art));
                if *cracked {
                    mark_wreck_cracks(commands, entity);
                }
            }
            FrozenArtType::SkinPlate(shape) => {
                commands
                    .entity(entity)
                    .insert((SectionFixture, ShipSkinMarker(*shape)));
            }
            FrozenArtType::Decor { asset, tint } => {
                commands.entity(entity).insert((
                    SectionFixture,
                    ShipDecorMarker {
                        model: AssetRef::Path(asset.clone()),
                        tint: *tint,
                    },
                ));
            }
            FrozenArtType::Exhaust(config) => {
                commands.entity(entity).insert(config.clone());
            }
            FrozenArtType::Light {
                color,
                intensity,
                range,
                radius,
            } => {
                commands.entity(entity).insert(PointLight {
                    color: *color,
                    intensity: *intensity,
                    range: *range,
                    radius: *radius,
                    shadow_maps_enabled: false,
                    ..default()
                });
            }
        }
        spawned.push(entity);
    }

    if let Some(physics) = record.physics {
        commands.entity(root).queue(physics.thaw());
    }
    root
}
