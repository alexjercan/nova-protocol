//! Combat one-shots: explosions, impacts, turret fire, torpedo launches and
//! deaths, the railgun's report and the kill stinger, each resolving the
//! target's authored sound or staying silent.
//!
//! Every cue names a category and where it happens; `nova_sound` owns the
//! level, the reach, the pan and the repeat budget. A cue on a section or a
//! hull plays at that entity and groups with its ship, so one hull's salvo or
//! one hull shedding its sections is one report. A cue with no body - a
//! torpedo's drive, its blast, its death - plays at a point and groups with
//! its world cell.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;

use crate::{
    prelude::*,
    sections::{
        railgun_section::{RailgunSectionFireSound, RailgunSlugImpactSound},
        torpedo_section::{
            TorpedoLaunchConfig, TorpedoSectionLaunchSound, TorpedoSectionSpawnerEntity,
        },
        turret_section::{TurretSectionFireSound, TurretSectionPartOf},
    },
};

/// Find the nearest `C` on `entity` or an ancestor. The damage/destroy
/// observers' target is the entity carrying Health - for sections that IS the
/// section entity, but an asteroid keeps its Health on a child node while the
/// snapshots sit on the rock's parent bundle, so the lookup walks up.
fn nearest<'a, C: Component>(
    entity: Entity,
    q: &'a Query<&C>,
    q_child_of: &Query<&ChildOf>,
) -> Option<&'a C> {
    let mut current = entity;
    loop {
        if let Ok(found) = q.get(current) {
            return Some(found);
        }
        match q_child_of.get(current) {
            Ok(&ChildOf(parent)) => current = parent,
            Err(_) => return None,
        }
    }
}

/// Trigger one world cue.
fn play(
    commands: &mut Commands,
    sound: Handle<AudioSource>,
    category: SoundCategoryType,
    at: SoundAt,
) {
    commands.trigger(PlaySound {
        sound,
        category,
        at,
    });
}

/// Explosion cue on any destruction that funnels through
/// `IntegrityDestroyMarker`: a section or an asteroid. A torpedo section is
/// skipped (see [`QuietDestroyMarker`]).
///
/// Played where the destroyed entity stands, in its ship's group: one
/// structure coming apart is one explosion. The place is read here because the
/// finale despawns the entity on this same flush, in no fixed order with this
/// observer.
pub(super) fn on_destroyed_play_explosion(
    add: On<Add<IntegrityDestroyMarker>>,
    asset_server: Res<AssetServer>,
    q_sounds: Query<&DestroySound>,
    q_child_of: Query<&ChildOf>,
    q_pose: Query<&GlobalTransform>,
    q_boundaries: Query<(), With<SoundGroupBoundary>>,
    q_quiet: Query<(), With<QuietDestroyMarker>>,
    mut commands: Commands,
) {
    // A torpedo section's death is a dud or an intercept, voiced on
    // `TorpedoKilled`; walking up from it would find the warhead's sound.
    if q_quiet.contains(add.entity) {
        return;
    }
    // AUTHORED-OR-SILENT: the destruction voice is the TARGET's authored
    // destroy_sound (per-target = per-material), found on the entity or an
    // ancestor (asteroid node shape) and resolved here.
    let Some(sound) = nearest(add.entity, &q_sounds, &q_child_of).and_then(|s| s.0.as_ref()) else {
        return;
    };
    let Ok(pose) = q_pose.get(add.entity) else {
        error!(
            "on_destroyed_play_explosion: {:?} has no world pose; its explosion is silent",
            add.entity
        );
        return;
    };
    play(
        &mut commands,
        sound.resolve(&asset_server),
        SoundCategoryType::Explosion,
        SoundAt::Destroyed {
            pose: pose.translation(),
            root: sound_root(add.entity, &q_child_of, &q_boundaries),
        },
    );
}

/// The reload cue, each time a batch lands in a magazine: the lance's breech,
/// the torpedo bay's rack. Played at the SECTION: a raider's lance chambering
/// across the arena is the tell that says the next one is coming.
///
/// AUTHORED-OR-SILENT on the section's [`SectionReloadSound`]. Every weapon
/// with a magazine reports a batch, and only the ones that author a reload
/// sound have one: a PDC's reload is a trickle with no moment in it, and no
/// turret carries the component.
pub(super) fn on_reload_landed_play_sfx(
    landed: On<SectionReloadLanded>,
    asset_server: Res<AssetServer>,
    q_sound: Query<&SectionReloadSound>,
    mut commands: Commands,
) {
    let section = landed.entity;
    let Some(handle) = q_sound
        .get(section)
        .ok()
        .and_then(|sound| sound.0.as_ref())
        .map(|r| r.resolve(&asset_server))
    else {
        return;
    };
    play(
        &mut commands,
        handle,
        SoundCategoryType::Reload,
        SoundAt::Entity(section),
    );
}

/// The hull-loss cue, on the frame a ship COLLAPSES.
///
/// The collapse edge, not the root's death: a ship stops being a ship the
/// moment it falls under its structural threshold, and what follows is several
/// frames of its sections peeling away one at a time
/// (`cascade_structural_collapse`). Hanging the cue on the root's eventual
/// despawn would put it after the wreck had already come apart on screen.
///
/// Its own category, so the section explosions it overlaps never swallow it.
///
/// AUTHORED-OR-SILENT on the hull's own [`ShipCollapseSound`]: a ship that
/// names none still comes apart, to the sound of its sections.
pub(super) fn on_collapse_play_hull_loss(
    add: On<Add<StructuralCollapseMarker>>,
    asset_server: Res<AssetServer>,
    q_sound: Query<&ShipCollapseSound>,
    mut commands: Commands,
) {
    let ship = add.entity;
    let Some(handle) = q_sound
        .get(ship)
        .ok()
        .and_then(|sound| sound.0.as_ref())
        .map(|r| r.resolve(&asset_server))
    else {
        return;
    };
    play(
        &mut commands,
        handle,
        SoundCategoryType::Collapse,
        SoundAt::Entity(ship),
    );
}

/// The hit voice: what the round that just landed sounds like against what it
/// landed on.
///
/// Both halves of "what hit what" are read here, and neither is authored. The
/// round side is [`SurfaceImpact::kind`]; the target side is the struck body's
/// [`ImpactSurface`], found by walking up from the hit (an asteroid keeps its
/// Health on a child node). Both are closed enums, so [`ImpactSounds`] answers
/// the pair with a `match` - every hit has a voice, and a body that carries no
/// tag at all is plate, which is what a nameless collider in this game is.
///
/// One round overrides the table: a railgun slug whose lance authored an
/// `impact_sound` carries it as [`RailgunSlugImpactSound`], and that plays in
/// the table's place as a [`SoundCategoryType::HeavyImpact`].
///
/// Played at the struck entity, so a blast raking a dozen of one hull's
/// colliders groups as one hull.
pub(super) fn on_surface_impact_play_sfx(
    impact: On<SurfaceImpact>,
    asset_server: Res<AssetServer>,
    impacts: Res<ImpactSounds>,
    q_slug_sound: Query<&RailgunSlugImpactSound>,
    q_surface: Query<&ImpactSurface>,
    q_child_of: Query<&ChildOf>,
    mut commands: Commands,
) {
    let authored = impact
        .source
        .and_then(|source| q_slug_sound.get(source).ok())
        .map(|sound| sound.0.resolve(&asset_server));
    let (sound, category) = match authored {
        Some(sound) => (sound, SoundCategoryType::HeavyImpact),
        None => {
            let surface = nearest(impact.entity, &q_surface, &q_child_of)
                .copied()
                .unwrap_or_default();
            (
                impacts.sound(impact.kind, surface).clone(),
                SoundCategoryType::Impact,
            )
        }
    };
    play(
        &mut commands,
        sound,
        category,
        SoundAt::Entity(impact.entity),
    );
}

/// Turret-fire cue when a round spawns, at the firing turret.
///
/// AUTHORED-OR-SILENT: the sound is the firing turret's
/// [`TurretSectionConfig::fire_sound`], snapshotted at spawn as
/// [`TurretSectionFireSound`] and resolved here - content owns the sound, and a
/// turret that authors none fires silently.
pub(super) fn on_turret_fire_play_sfx(
    fired: On<RoundFired>,
    asset_server: Res<AssetServer>,
    q_projectile: Query<&TurretSectionPartOf>,
    q_fire_sound: Query<&TurretSectionFireSound>,
    mut commands: Commands,
) {
    // `TurretSectionPartOf` names the firing turret: the shell is a fresh
    // root with no ship above it, and whose gun it left is the question.
    let Ok(part_of) = q_projectile.get(fired.round) else {
        return;
    };
    let Some(sound) = q_fire_sound.get(part_of.0).ok().and_then(|s| s.0.as_ref()) else {
        return;
    };
    play(
        &mut commands,
        sound.resolve(&asset_server),
        SoundCategoryType::Weapon,
        SoundAt::Entity(part_of.0),
    );
}

/// Launch cue when a torpedo projectile spawns, at the firing bay.
///
/// AUTHORED-OR-SILENT: the sound is the firing bay's
/// [`TorpedoSectionConfig::launch_sound`], snapshotted onto the bay's spawner
/// as [`TorpedoSectionLaunchSound`] and reached from the projectile via its
/// [`TorpedoSectionSpawnerEntity`] back-ref (the same path the launch flash
/// effect takes).
///
/// Every bay on a hull fires on one frame, and the bays share the hull's
/// group, so a salvo is one report while two ships firing at once are two.
pub(super) fn on_torpedo_launch_play_sfx(
    launched: On<TorpedoLaunched>,
    asset_server: Res<AssetServer>,
    q_projectile: Query<&TorpedoSectionSpawnerEntity>,
    q_launch_sound: Query<&TorpedoSectionLaunchSound>,
    mut commands: Commands,
) {
    let Ok(spawner) = q_projectile.get(launched.torpedo) else {
        return;
    };
    let Some(sound) = q_launch_sound
        .get(spawner.0)
        .ok()
        .and_then(|s| s.0.as_ref())
    else {
        return;
    };
    play(
        &mut commands,
        sound.resolve(&asset_server),
        SoundCategoryType::Launch,
        SoundAt::Entity(spawner.0),
    );
}

/// The drive lighting, when a torpedo's cold coast ends.
///
/// AUTHORED-OR-SILENT: the bay's `ignition_sound`, read off the torpedo's own
/// [`TorpedoLaunchConfig`] snapshot, so a torpedo thawed mid-coast still has
/// it. A torpedo has no ship above it, so the cue plays at the point where the
/// drive lit; a salvo's drives light in one cell on one frame, and that is one
/// ignition.
pub(super) fn on_torpedo_ignited_play_sfx(
    ignited: On<TorpedoIgnited>,
    asset_server: Res<AssetServer>,
    q_torpedo: Query<&TorpedoLaunchConfig>,
    mut commands: Commands,
) {
    let Ok(config) = q_torpedo.get(ignited.torpedo) else {
        return;
    };
    let Some(sound) = config.ignition_sound.as_ref() else {
        return;
    };
    play(
        &mut commands,
        sound.resolve(&asset_server),
        SoundCategoryType::Ignition,
        SoundAt::Point(ignited.at),
    );
}

/// The warhead, as a torpedo's blast lands.
///
/// AUTHORED-OR-SILENT: the bay's `detonation_sound`, which the fuze moves from
/// the torpedo onto the blast it spawns ([`DestroySound`]), because the
/// torpedo is despawned in the same flush. A dud or an intercept spawns no
/// blast, so neither ever plays it.
///
/// The blast has no ship above it: it plays at its point, and a salvo
/// bursting in one cell is one boom.
pub(super) fn on_torpedo_blast_play_detonation(
    add: On<Add<NovaBlast>>,
    asset_server: Res<AssetServer>,
    q_blast: Query<(&Transform, &DestroySound), With<TorpedoSectionPartOf>>,
    mut commands: Commands,
) {
    let Ok((transform, sound)) = q_blast.get(add.entity) else {
        return;
    };
    let Some(sound) = sound.0.as_ref() else {
        return;
    };
    // Spawned this flush and unparented: the Transform is the world pose.
    play(
        &mut commands,
        sound.resolve(&asset_server),
        SoundCategoryType::Explosion,
        SoundAt::Point(transform.translation),
    );
}

/// The dud or the intercept, when a torpedo dies with its warhead unfired.
///
/// AUTHORED-OR-SILENT: the bay's `dud_sound` or `intercept_sound`, read off
/// the torpedo's own [`TorpedoLaunchConfig`] snapshot, so a torpedo whose bay
/// is gone still has its voice. Every torpedo, the player's and a hostile's.
///
/// At the point it died: point defense breaks up a salvo in one patch of sky,
/// and that cell is one burst.
pub(super) fn on_torpedo_killed_play_sfx(
    killed: On<TorpedoKilled>,
    asset_server: Res<AssetServer>,
    q_config: Query<&TorpedoLaunchConfig>,
    mut commands: Commands,
) {
    let Ok(config) = q_config.get(killed.torpedo) else {
        return;
    };
    let sound = match killed.death {
        TorpedoDeathType::Contact => &config.dud_sound,
        TorpedoDeathType::Damage => &config.intercept_sound,
    };
    let Some(sound) = sound.as_ref() else {
        return;
    };
    play(
        &mut commands,
        sound.resolve(&asset_server),
        SoundCategoryType::TorpedoDeath,
        SoundAt::Point(killed.at),
    );
}

/// The kill stinger, once per hull the player's own fire got: a round, a
/// slug, a blast or a ram, whichever landed inside the credit window.
///
/// A cockpit cue, on [`SoundBus::Ui`]: the computer confirming the kill, not
/// the kill itself, which has its own explosion out in the world.
/// AUTHORED-OR-SILENT on the player ship's [`ShipFeedbackSounds::kill_confirm`].
pub(super) fn on_player_kill_play_stinger(
    _confirmed: On<PlayerKillConfirmed>,
    asset_server: Res<AssetServer>,
    q_player: Query<&ShipFeedbackSounds, With<PlayerSpaceshipMarker>>,
    mut commands: Commands,
) {
    let Some(handle) = q_player
        .iter()
        .next()
        .and_then(|sounds| sounds.kill_confirm.as_ref())
        .map(|sound| sound.resolve(&asset_server))
    else {
        return;
    };
    play(
        &mut commands,
        handle,
        SoundCategoryType::Cockpit,
        SoundAt::Ui,
    );
}

/// The lance's report, on the tick the shot leaves, at the lance.
///
/// AUTHORED-OR-SILENT like the turret and the bay. Answers [`RailgunFired`]
/// rather than the slug's spawn: the shot is the event, the slug is one
/// consequence of it.
pub(super) fn on_railgun_fire_play_sfx(
    fired: On<RailgunFired>,
    asset_server: Res<AssetServer>,
    q_fire_sound: Query<&RailgunSectionFireSound>,
    mut commands: Commands,
) {
    let Some(handle) = q_fire_sound
        .get(fired.entity)
        .ok()
        .and_then(|sound| sound.0.as_ref())
        .map(|asset_ref| asset_ref.resolve(&asset_server))
    else {
        return;
    };
    play(
        &mut commands,
        handle,
        SoundCategoryType::HeavyWeapon,
        SoundAt::Entity(fired.entity),
    );
}
