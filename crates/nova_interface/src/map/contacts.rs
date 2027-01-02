//! What the map knows about: contact kinds, their colours and codes, and the
//! [`MapContacts`] system param that derives the live list from the world.
//!
//! Codes are assigned per kind and held stable across frames, so a label names
//! the same ship a moment later. A code changes only across the objective
//! boundary: a body that takes an objective marker reads `OBJ-n`, and one that
//! loses it takes a fresh code of its kind. A station reads its chart code
//! instead, `STN-n`, or a bare `STN` while the chart has not found it. A body
//! a held job marks ([`body_jobs`]) reads that job's `JOB-n`, the first by
//! accept order, as the HUD chip and the Sectors rows call it.
//!
//! A ship or a piece of terrain that wears an [`ObjectiveMarkerTarget`], or
//! that a held job marks, is one Objective contact that keeps its body icon
//! and name. A marked own ship stays the one `SELF` contact. A standalone
//! scenario marker is named by its label: no content field links it to a
//! [`GameObjectives`] entry, so the map names none.
//!
//! Touch this module when adding a kind of thing the map can show.

use std::borrow::Cow;

use bevy::{ecs::system::SystemParam, platform::collections::HashMap, prelude::*};
use nova_events::{
    prelude::{EntityId, EntityTypeName, GeneratedBodyId, ASTEROID_TYPE_NAME, PLANET_TYPE_NAME},
    units::prelude::*,
};
use nova_gameplay::prelude::*;
use nova_hud::prelude::CHART_PLANET_COLOR;
use nova_ship::prelude::{BodyRadius, HullEnvelopeRadius};
use nova_ui::theme::UiColorType;

use super::chart::{chart_mark_code, MapChartMarkType};
use crate::icons::BodyIconType;

/// What a map contact is, driving its color language and panel label.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MapContactKind {
    /// The player ship.
    OwnShip,
    /// A ship on the player's side.
    Ally,
    /// A ship on the enemy side.
    Enemy,
    /// Anything other than the own ship that wears an objective marker: a
    /// marked ship, station or body, or a standalone nav marker.
    Objective,
    /// An asteroid.
    Terrain,
    /// A ship on no side.
    Neutral,
    /// A planet.
    Planet,
}

impl MapContactKind {
    /// The theme colour a contact of this kind reads in: its blip icon, its
    /// legend entry and its contact panel.
    pub(crate) fn color(self) -> UiColorType {
        match self {
            MapContactKind::OwnShip => UiColorType::Text,
            MapContactKind::Ally => UiColorType::Info,
            MapContactKind::Enemy => UiColorType::Danger,
            MapContactKind::Objective => UiColorType::Accent,
            MapContactKind::Terrain | MapContactKind::Neutral => UiColorType::TextSecondary,
            MapContactKind::Planet => CHART_PLANET_COLOR,
        }
    }

    /// The code prefix for this kind (`SELF`, `ALLY`, `ENEMY`, `OBJ`, `AST`,
    /// `NEU`, `PLN`), the
    /// stem of the unique per-contact [`MapContactCode`] labels.
    pub(crate) fn code_prefix(self) -> &'static str {
        match self {
            MapContactKind::OwnShip => "SELF",
            MapContactKind::Ally => "ALLY",
            MapContactKind::Enemy => "ENEMY",
            MapContactKind::Objective => "OBJ",
            MapContactKind::Terrain => "AST",
            MapContactKind::Neutral => "NEU",
            MapContactKind::Planet => "PLN",
        }
    }

    /// A dense index for this kind, the map legend's sort rank.
    pub(crate) fn code_slot(self) -> usize {
        match self {
            MapContactKind::OwnShip => 0,
            MapContactKind::Ally => 1,
            MapContactKind::Enemy => 2,
            MapContactKind::Objective => 3,
            MapContactKind::Terrain => 4,
            MapContactKind::Neutral => 5,
            MapContactKind::Planet => 6,
        }
    }
}

/// Classify a non-player ship by how it stands to the player's side, shared by
/// the contact model and the code-minting pass so the two never disagree on a
/// ship's kind. A Neutral ship answering the `player`'s fire is Enemy while
/// it does; `player` is a placeholder when no player ship exists.
pub(crate) fn ship_contact_kind(player: Entity, ship: HostilityParty<'_>) -> MapContactKind {
    // The player's ship flies no civilization, so a civilization edge never
    // decides a pair with it.
    let viewer = HostilityParty {
        entity: player,
        allegiance: Some(&Allegiance::Player),
        retaliation: None,
        civilization: None,
    };
    match ship_hostility(viewer, ship) {
        HostilityType::Hostile => MapContactKind::Enemy,
        HostilityType::Own => MapContactKind::Ally,
        HostilityType::Neutral => MapContactKind::Neutral,
    }
}

/// One plotted contact: its live world position plus range/bearing relative to
/// the player ship.
#[derive(Clone)]
pub struct MapContact {
    /// The contact's entity.
    pub entity: Entity,
    /// What the contact is.
    pub kind: MapContactKind,
    /// What the contact is drawn as.
    pub(crate) body: BodyIconType,
    /// The label (`SELF`, `ENEMY-1`, ...), as `assign_map_contact_codes`
    /// minted it, or a station's chart code. Unique except the bare `STN` of
    /// every station the chart has not found.
    pub code: String,
    /// The contact's name: `Faction / Ship` for a generated hull, else
    /// its own name ([`ContactName`]).
    pub name: ContactName,
    /// The contact's live world position, in engine units.
    pub world_pos: Vec3,
    /// Range from the player ship in world units - it is measured off live
    /// transforms. It crosses to meters where it is rendered, and the shared
    /// distance policy formats it from there.
    pub range: f32,
    /// A dead hull: a ship or station that wears [`NeutralizedMarker`] or
    /// [`DerelictShipMarker`], which the target inset reads `WRECK` too.
    pub(crate) wreck: bool,
}

impl MapContact {
    /// Whether the contact is a dead hull, as the map and the target inset
    /// read it.
    pub fn wreck(&self) -> bool {
        self.wreck
    }

    /// The range from the player ship through the shared player-facing
    /// distance policy: 1 world unit is 10 m, meters below 1 km and
    /// kilometers above.
    pub(crate) fn range_text(&self) -> String {
        nova_ui::units::distance(Meters::from_engine(self.range))
    }
}

/// Bundled queries that enumerate every plottable contact.
#[derive(SystemParam)]
pub struct MapContacts<'w, 's> {
    pub(crate) player: Query<
        'w,
        's,
        (
            Entity,
            &'static GlobalTransform,
            Option<&'static Name>,
            Has<NeutralizedMarker>,
            Has<DerelictShipMarker>,
            Option<&'static HullIdentity>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    pub(crate) ships: Query<
        'w,
        's,
        (
            Entity,
            &'static GlobalTransform,
            Option<&'static Name>,
            Option<&'static Allegiance>,
            Option<&'static RetaliationTarget>,
            Option<&'static GeneratedBodyId>,
            Has<StationMarker>,
            Has<NeutralizedMarker>,
            Has<DerelictShipMarker>,
            Option<&'static HullIdentity>,
        ),
        (
            With<SpaceshipRootMarker>,
            Without<PlayerSpaceshipMarker>,
            Without<PropHullMarker>,
        ),
    >,
    pub(crate) objectives: Query<
        'w,
        's,
        (
            Entity,
            &'static GlobalTransform,
            &'static ObjectiveMarkerTarget,
        ),
    >,
    pub(crate) terrain: Query<
        'w,
        's,
        (
            Entity,
            &'static GlobalTransform,
            &'static EntityTypeName,
            Option<&'static Name>,
        ),
        Without<SpaceshipRootMarker>,
    >,
    /// The marker on a ship or a piece of terrain, which the relation and
    /// terrain loops plot as an Objective.
    pub(crate) markers: Query<'w, 's, &'static ObjectiveMarkerTarget>,
    /// The generated id the panel looks up held jobs by.
    pub(crate) generated: Query<'w, 's, &'static GeneratedBodyId>,
    /// The held jobs, whose marks name a body by its generated id.
    pub(crate) jobs: Res<'w, Jobs>,
    /// The player's hold, which makes a procurement or a recovery ready and
    /// moves its mark to its poster ([`Jobs::marked_body`]).
    pub(crate) holds: Query<
        'w,
        's,
        &'static ShipInventory,
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    /// The minted label of any contact that has one; read-only. Minting itself
    /// happens in [`assign_map_contact_codes`] via `Commands`.
    pub(crate) codes: Query<'w, 's, &'static MapContactCode>,
    /// The stable authored id of any contact that has one, used as the
    /// deterministic sort key when minting codes.
    pub(crate) ids: Query<'w, 's, &'static EntityId>,
    /// The found order a generated station's `STN-n` code comes from.
    pub(crate) chart: Res<'w, Chart>,
    /// A ship's live containment radius, published every fixed tick.
    pub(crate) envelopes: Query<'w, 's, &'static HullEnvelopeRadius>,
    /// An authored body's bounding radius - asteroids, planetoids, beacons.
    pub(crate) bodies: Query<'w, 's, &'static BodyRadius>,
}

impl MapContacts<'_, '_> {
    /// How big `entity` actually is, in world units: a ship's live hull
    /// envelope, else its authored body radius, else nothing - which is the
    /// honest answer for a nav marker.
    pub fn radius_of(&self, entity: Entity) -> Option<f32> {
        self.envelopes
            .get(entity)
            .map(|envelope| **envelope)
            .ok()
            .or_else(|| self.bodies.get(entity).map(|body| **body).ok())
            .filter(|radius| *radius > 0.0)
    }

    /// The `JOB-n` of the first held job, by accept order, that marks
    /// `entity`; none when no held job marks it.
    fn job_code(&self, entity: Entity) -> Option<String> {
        let id = self.generated.get(entity).ok()?;
        body_jobs(&self.jobs, self.player_hold(), id)
            .first()
            .and_then(|job| self.jobs.mark_code(&job.id))
    }

    /// Whether any held job currently marks `entity`, using the hoisted player
    /// `hold` without allocating the `JOB-n` label.
    fn has_job_mark(&self, entity: Entity, hold: Option<&ShipInventory>) -> bool {
        if self.jobs.held().is_empty() {
            return false;
        }
        let Ok(id) = self.generated.get(entity) else {
            return false;
        };
        self.jobs
            .held()
            .iter()
            .any(|job| self.jobs.marked_body(job, hold) == Some(id))
    }

    /// Whether `entity` reads as an Objective: it wears a marker or a held
    /// job marks it.
    fn is_objective(&self, entity: Entity, hold: Option<&ShipInventory>) -> bool {
        self.markers.contains(entity) || self.has_job_mark(entity, hold)
    }

    /// Whether the own-ship, relation or terrain loop plots `entity`, so the
    /// objective loop leaves its marker to that one contact.
    fn plots_as_body(&self, entity: Entity) -> bool {
        self.player.contains(entity)
            || self.ships.contains(entity)
            || self
                .terrain
                .get(entity)
                .is_ok_and(|(_, _, type_name, _)| is_terrain(type_name))
    }

    /// The player ship's hold, none while no player ship stands or it
    /// carries no hold.
    pub(crate) fn player_hold(&self) -> Option<&ShipInventory> {
        self.holds.iter().next()
    }

    /// The player ship's entity and world position, if one exists.
    pub(crate) fn player_frame(&self) -> Option<(Entity, Vec3)> {
        self.player
            .iter()
            .next()
            .map(|(entity, gt, ..)| (entity, gt.translation()))
    }

    /// The minted code for an entity. The own ship is always `SELF`; any
    /// other contact has none until [`assign_map_contact_codes`] mints it.
    ///
    /// No fallback to the contact's name: a streamed ship's name says whose
    /// it is, and a ship's blip keeps the label it spawned with.
    pub(crate) fn code_for(&self, entity: Entity, kind: MapContactKind) -> Option<String> {
        match self.codes.get(entity) {
            Ok(code) => Some(code.0.clone()),
            Err(_) if kind == MapContactKind::OwnShip => Some(kind.code_prefix().to_string()),
            Err(_) => None,
        }
    }

    /// A stable sort key for an entity: its authored [`EntityId`] when present,
    /// else its debug form, so minted indices are deterministic within a session.
    pub(crate) fn sort_key(&self, entity: Entity) -> Cow<'_, str> {
        self.ids
            .get(entity)
            .ok()
            .map(|id| Cow::Borrowed(id.0.as_str()))
            .unwrap_or_else(|| Cow::Owned(format!("{entity:?}")))
    }

    /// Visit every contact entity with its kind in the deterministic
    /// classification order used by [`Self::collect`] (via
    /// [`ship_contact_kind`]), without allocating sort keys or a scratch list.
    pub(crate) fn visit_classified(&self, mut visit: impl FnMut(Entity, MapContactKind)) {
        let player = self.player_frame().map(|(player, _)| player);
        let hold = self.player_hold();
        if let Some(player) = player {
            visit(player, MapContactKind::OwnShip);
        }
        for (entity, _, _, allegiance, retaliation, _, station, ..) in &self.ships {
            // A station reads its chart code, so it takes no ship index.
            if station {
                continue;
            }
            let kind = if self.is_objective(entity, hold) {
                MapContactKind::Objective
            } else {
                ship_contact_kind(
                    player.unwrap_or(Entity::PLACEHOLDER),
                    HostilityParty {
                        entity,
                        allegiance,
                        retaliation,
                        civilization: None,
                    },
                )
            };
            visit(entity, kind);
        }
        for (entity, _, _) in &self.objectives {
            if self.plots_as_body(entity) {
                continue;
            }
            visit(entity, MapContactKind::Objective);
        }
        for (entity, _, type_name, _) in &self.terrain {
            if !is_terrain(type_name) {
                continue;
            }
            let kind = if self.is_objective(entity, hold) {
                MapContactKind::Objective
            } else {
                terrain_kind(type_name)
            };
            visit(entity, kind);
        }
    }

    /// The focus point the map orbits (the player, or the world origin).
    pub(crate) fn focus(&self) -> Vec3 {
        self.player_frame()
            .map(|(_, pos)| pos)
            .unwrap_or(Vec3::ZERO)
    }

    /// Enumerate every contact with its live range, own ship first. A
    /// contact waits for its minted code, so it shows on the pass after
    /// [`assign_map_contact_codes`] first sees it. A station shows at once.
    pub fn collect(&self) -> Vec<MapContact> {
        let (player_entity, player_pos) = self
            .player_frame()
            .unwrap_or((Entity::PLACEHOLDER, Vec3::ZERO));

        let mut contacts = Vec::new();
        if let Some((_, _, name, neutralized, derelict, identity)) = self.player.iter().next() {
            let name = ContactName::of(name, identity).unwrap_or_else(|| ContactName {
                faction: None,
                body: "NOVA".to_string(),
            });
            let code = self
                .code_for(player_entity, MapContactKind::OwnShip)
                .expect("the own ship is always SELF");
            contacts.push(MapContact {
                entity: player_entity,
                kind: MapContactKind::OwnShip,
                body: BodyIconType::Ship,
                code,
                name,
                world_pos: player_pos,
                range: 0.0,
                wreck: neutralized || derelict,
            });
        }
        for (
            entity,
            gt,
            name,
            allegiance,
            retaliation,
            generated,
            station,
            neutralized,
            derelict,
            identity,
        ) in &self.ships
        {
            let world_pos = gt.translation();
            let range = world_pos.distance(player_pos);
            let relation = ship_contact_kind(
                player_entity,
                HostilityParty {
                    entity,
                    allegiance,
                    retaliation,
                    civilization: None,
                },
            );
            // A station keeps its head and its code: its jobs read as tags.
            let job = (!station).then(|| self.job_code(entity)).flatten();
            let kind = if self.markers.contains(entity) || job.is_some() {
                MapContactKind::Objective
            } else {
                relation
            };
            // A station keeps its relation colour but reads the chart's code.
            // An authored station has no generated id and the chart finds
            // only generated ones, so it reads the bare stem for good.
            let code = if station {
                generated
                    .and_then(|id| {
                        chart_mark_code(&self.chart, &MapChartMarkType::Station(id.clone()))
                    })
                    .unwrap_or_else(|| "STN".to_string())
            } else if let Some(job) = job {
                job
            } else {
                let Some(code) = self.code_for(entity, kind) else {
                    continue;
                };
                code
            };
            let name = ContactName::of(name, identity).unwrap_or_else(|| ContactName {
                faction: None,
                body: "CONTACT".to_string(),
            });
            contacts.push(MapContact {
                entity,
                kind,
                body: if station {
                    BodyIconType::Station
                } else {
                    BodyIconType::Ship
                },
                code,
                name,
                world_pos,
                range,
                wreck: neutralized || derelict,
            });
        }
        for (entity, gt, marker) in &self.objectives {
            if self.plots_as_body(entity) {
                continue;
            }
            let world_pos = gt.translation();
            let Some(code) = self.code_for(entity, MapContactKind::Objective) else {
                continue;
            };
            let range = world_pos.distance(player_pos);
            let name = ContactName {
                faction: None,
                body: marker.label.to_uppercase(),
            };
            contacts.push(MapContact {
                entity,
                kind: MapContactKind::Objective,
                body: BodyIconType::Objective,
                code,
                name,
                world_pos,
                range,
                wreck: false,
            });
        }
        for (entity, gt, type_name, name) in &self.terrain {
            if !is_terrain(type_name) {
                continue;
            }
            let world_pos = gt.translation();
            let range = world_pos.distance(player_pos);
            let relation = terrain_kind(type_name);
            let job = self.job_code(entity);
            let kind = if self.markers.contains(entity) || job.is_some() {
                MapContactKind::Objective
            } else {
                relation
            };
            let Some(code) = job.or_else(|| self.code_for(entity, kind)) else {
                continue;
            };
            // The body's own name, as the target inset captions it: a
            // streamed rock reads its kind (`Ice asteroid`), a world its
            // name. A body spawned without one reads its kind word.
            let name = ContactName {
                faction: None,
                body: name.map_or_else(
                    || terrain_name(type_name).to_string(),
                    |name| name.as_str().to_string(),
                ),
            };
            contacts.push(MapContact {
                entity,
                kind,
                body: if type_name.0 == PLANET_TYPE_NAME {
                    BodyIconType::Planet
                } else {
                    BodyIconType::Asteroid
                },
                code,
                name,
                world_pos,
                range,
                wreck: false,
            });
        }
        contacts
    }
}

/// The held jobs whose mark stands on the body `id` ([`Jobs::marked_body`]
/// against the player's `hold`), in accept order: the jobs a pick of that
/// body links. A procurement not ready marks no body, and a ready job marks
/// its poster.
pub(crate) fn body_jobs<'a>(
    jobs: &'a Jobs,
    hold: Option<&ShipInventory>,
    id: &GeneratedBodyId,
) -> Vec<&'a Job> {
    jobs.held()
        .iter()
        .filter(|job| jobs.marked_body(job, hold) == Some(id))
        .collect()
}

/// Whether `existing` lacks a code or crosses the OwnShip or Objective
/// boundary for `kind`. Avoids parsing numeric suffixes on steady-state
/// contacts whose prefix already agrees with `kind`.
fn needs_code_assignment(existing: Option<&MapContactCode>, kind: MapContactKind) -> bool {
    let Some(existing) = existing else {
        return true;
    };
    let own = MapContactKind::OwnShip.code_prefix();
    // A Switch moves the own ship: the hull taken and the hull left
    // each cross the own-ship boundary.
    if (kind == MapContactKind::OwnShip) != (existing.0 == own) {
        return true;
    }
    let Some((prefix, tail)) = existing.0.rsplit_once('-') else {
        return false;
    };
    let objective = MapContactKind::Objective.code_prefix();
    if (kind == MapContactKind::Objective) == (prefix == objective) {
        return false;
    }
    tail.parse::<u32>().is_ok()
}

fn insert_contact_code(
    commands: &mut Commands,
    next: &mut HashMap<&str, u32>,
    entity: Entity,
    kind: MapContactKind,
) {
    let code = if kind == MapContactKind::OwnShip {
        // Exactly one own ship: the bare prefix, no index.
        kind.code_prefix().to_string()
    } else {
        let slot = next.entry(kind.code_prefix()).or_default();
        *slot += 1;
        format!("{}-{}", kind.code_prefix(), *slot)
    };
    commands.entity(entity).insert(MapContactCode(code));
}

/// Mint a stable [`MapContactCode`] for every contact that lacks one. Runs as a
/// system (like `assign_section_codes`) so it sees entities spawned this frame;
/// a new contact takes the next free index for its prefix. An existing code
/// changes only across the objective and own-ship boundaries: an Objective
/// contact whose code is not `OBJ-n`, or another contact whose code is, takes
/// the next free index of its kind, and so does a hull left by a Switch that
/// still reads `SELF`. The own ship is always the bare `SELF` prefix (exactly one);
/// every other kind gets `PREFIX-n`.
pub fn assign_map_contact_codes(mut commands: Commands, contacts: MapContacts) {
    let mut unassigned: Vec<(Entity, MapContactKind)> = Vec::new();
    contacts.visit_classified(|entity, kind| {
        if needs_code_assignment(contacts.codes.get(entity).ok(), kind) {
            unassigned.push((entity, kind));
        }
    });
    if unassigned.is_empty() {
        return;
    }

    // The highest index already handed out per prefix among live contacts, so
    // new contacts continue the sequence rather than colliding. Deferred to
    // frames that assign or recode at least one non-OwnShip contact, and
    // counted by the stored prefix, not the live kind: a retaliating Neutral
    // reads Enemy but keeps its `NEU-n`.
    let mut next: HashMap<&str, u32> = HashMap::new();
    if unassigned
        .iter()
        .any(|(_, kind)| *kind != MapContactKind::OwnShip)
    {
        let own = MapContactKind::OwnShip.code_prefix();
        contacts.visit_classified(|entity, kind| {
            let Ok(existing) = contacts.codes.get(entity) else {
                return;
            };
            if (kind == MapContactKind::OwnShip) != (existing.0 == own) {
                return;
            }
            if let Some((prefix, index)) = existing
                .0
                .rsplit_once('-')
                .and_then(|(prefix, tail)| Some((prefix, tail.parse::<u32>().ok()?)))
            {
                let slot = next.entry(prefix).or_default();
                *slot = (*slot).max(index);
            }
        });
    }

    if unassigned.len() > 1 {
        // Deterministic order: by the stable authored id, so indices match across runs.
        let mut keyed: Vec<(Entity, MapContactKind, Cow<'_, str>)> = unassigned
            .into_iter()
            .map(|(entity, kind)| (entity, kind, contacts.sort_key(entity)))
            .collect();
        keyed.sort_by(|a, b| a.2.cmp(&b.2));
        for (entity, kind, _) in keyed {
            insert_contact_code(&mut commands, &mut next, entity, kind);
        }
    } else {
        let (entity, kind) = unassigned[0];
        insert_contact_code(&mut commands, &mut next, entity, kind);
    }
}

/// Whether an entity type name is a body the tactical map draws as terrain.
///
/// The map's terrain query is every named entity that is not a ship, so it
/// has to filter by name. Two names qualify: a rock and a world. A kind that
/// is added and NOT listed here vanishes from the map silently, which is why
/// this is one function rather than a comparison repeated per call site.
fn is_terrain(type_name: &EntityTypeName) -> bool {
    matches!(type_name.0.as_str(), ASTEROID_TYPE_NAME | PLANET_TYPE_NAME)
}

/// The contact kind of one piece of terrain.
fn terrain_kind(type_name: &EntityTypeName) -> MapContactKind {
    if type_name.0 == PLANET_TYPE_NAME {
        MapContactKind::Planet
    } else {
        MapContactKind::Terrain
    }
}

/// What the map calls one piece of terrain that carries no [`Name`].
fn terrain_name(type_name: &EntityTypeName) -> &'static str {
    if type_name.0 == PLANET_TYPE_NAME {
        "PLANET"
    } else {
        "ASTEROID"
    }
}
