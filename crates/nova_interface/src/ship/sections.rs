//! What the Ship pane knows about a section: its stable code, its
//! description, and the [`ShipSectionView`] that renders integrity and status
//! from live components.
//!
//! Codes are assigned per damage class and held stable so a typed code keeps
//! meaning the same section.
//!
//! Touch this module when adding a section fact the Ship pane displays.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_input::prelude::{InputBindings, InputSource};
use nova_ship::prelude::*;
use nova_ui::theme::UiColorType;

use crate::terminal::section_kind_from_markers;

/// A short, stable, human-readable handle for a ship section (`HULL-3`, `PDC-1`),
/// the label identity the Ship pane uses.
/// Assigned per session by `assign_section_codes` from the section kind + a
/// stable index; the underlying grid `EntityId` stays the section's real identity.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct SectionCode(pub String);

/// What the Ship view shows: the player ship, a hull the Ships pane's Info
/// shows read-only, or the owned station whose helm the player holds.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShipSubjectType {
    /// The player ship, with every edit.
    #[default]
    Player,
    /// A hull for hire the Ships pane's Info shows read-only. Info sets it
    /// and the Ships pane's `end_hull_info` ends it when the
    /// Ship pane closes. The view turns, zooms and selects as usual, and
    /// every edit is off: no Catalogue, no part in hand, no Delete, Rebind
    /// or Repair, no rebuild list and no station outlines.
    Info(Entity),
    /// The owned station of the [`StationHelm`]: the subject follows the
    /// helm ([`follow_station_helm`]).
    // TODO(20261130-091537): the refit site (catalogue, place, delete,
    // repair) reads the player ship only, so a station subject edits
    // nothing yet, as Info. Remove this note and let the Station arm edit
    // when slice 6 makes the site resolve the subject.
    Station(Entity),
}

/// The Ship view's subject ([`ShipSubjectType`]).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShipViewSubject(pub ShipSubjectType);

impl ShipViewSubject {
    /// The subject the helm gives when no Info shows: its station, else the
    /// player ship.
    pub fn of_helm(helm: &StationHelm) -> Self {
        Self(
            helm.0
                .map_or(ShipSubjectType::Player, ShipSubjectType::Station),
        )
    }

    /// The hull shown in place of the player ship, if any.
    pub fn hull(&self) -> Option<Entity> {
        match self.0 {
            ShipSubjectType::Player => None,
            ShipSubjectType::Info(hull) | ShipSubjectType::Station(hull) => Some(hull),
        }
    }
}

/// Run condition: the Ship view shows the player ship, so its edits apply.
pub(crate) fn ship_view_editable(subject: Res<ShipViewSubject>) -> bool {
    subject.0 == ShipSubjectType::Player
}

/// Keep the Ship view's subject on the helm's: the station while the player
/// holds its helm, else the player ship. An Info subject stays until its
/// pane closes.
pub(crate) fn follow_station_helm(helm: Res<StationHelm>, mut subject: ResMut<ShipViewSubject>) {
    if matches!(subject.0, ShipSubjectType::Info(_)) {
        return;
    }
    subject.set_if_neq(ShipViewSubject::of_helm(&helm));
}

/// The code prefix for a section kind (`HULL`, `THR`, `CTL`, `PDC` for turrets,
/// `TRB` for torpedo bays, `RAIL` for railguns, `DOCK` for docking ports, `CGO`
/// for cargo intakes, `MNG` for mining emitters).
pub(crate) fn code_prefix(kind: SectionClass) -> &'static str {
    match kind {
        SectionClass::Hull => "HULL",
        SectionClass::Thruster => "THR",
        SectionClass::Controller => "CTL",
        SectionClass::Turret => "PDC",
        SectionClass::Torpedo => "TRB",
        SectionClass::Railgun => "RAIL",
        SectionClass::Docking => "DOCK",
        SectionClass::CargoIntake => "CGO",
        SectionClass::Mining => "MNG",
    }
}

/// How many dense kind indices [`kind_index`] hands out. Moves with it: the
/// per-kind counter array is sized from this, so a new section kind is one
/// arm and one number, never a silently short array.
pub(crate) const KIND_COUNT: usize = 9;

/// A dense index for a section kind, for the per-kind next-index counters.
pub(crate) fn kind_index(kind: SectionClass) -> usize {
    match kind {
        SectionClass::Hull => 0,
        SectionClass::Thruster => 1,
        SectionClass::Controller => 2,
        SectionClass::Turret => 3,
        SectionClass::Torpedo => 4,
        SectionClass::Railgun => 5,
        SectionClass::Docking => 6,
        SectionClass::CargoIntake => 7,
        SectionClass::Mining => 8,
    }
}

/// The code of design section `id`: its class prefix and its index among the
/// design's sections of that class in id order ([`ShipDesignSections::class_index`]).
/// A lost section and its rebuild show the same code.
pub fn design_section_code(design: &ShipDesignSections, id: &str) -> Option<String> {
    design
        .class_index(id)
        .map(|(class, index)| format!("{}-{index}", code_prefix(class)))
}

/// Assign a stable [`SectionCode`] to every section of the player ship, and of
/// the [`ShipViewSubject`] while there is one, that lacks one.
/// Runs as a system (not an `Add` observer) so it sees sections inserted by the
/// deferred spawn inside the ship-root `Add` observer
/// (`require-default-lands-after-root-add-observer`). Existing codes are never
/// reassigned. A section of the ship's design takes its design code
/// ([`design_section_code`]), so a rebuilt section gets its old code back. A
/// section of a hand-built ship with no design takes the next free index for
/// its kind.
#[expect(
    clippy::type_complexity,
    reason = "one query term per section kind the code assignment reads"
)]
pub(crate) fn assign_section_codes(
    mut commands: Commands,
    q_player: Query<
        (Entity, Option<&ShipDesignSections>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    subject: Res<ShipViewSubject>,
    q_subject: Query<(Entity, Option<&ShipDesignSections>), With<SpaceshipRootMarker>>,
    q_sections: Query<
        (
            Entity,
            &ChildOf,
            Option<&SectionCode>,
            Option<&EntityId>,
            Option<&SectionClass>,
            Has<HullSectionMarker>,
            Has<ControllerSectionMarker>,
            Has<ThrusterSectionMarker>,
            Has<TurretSectionMarker>,
            Has<TorpedoSectionMarker>,
        ),
        With<SectionMarker>,
    >,
) {
    let player = q_player.single().ok();
    let shown = subject.hull().and_then(|hull| q_subject.get(hull).ok());
    for (ship, design) in player.into_iter().chain(shown) {
        assign_ship_codes(&mut commands, ship, design, &q_sections);
    }
}

/// Assign the missing [`SectionCode`]s of `ship`'s sections, see
/// [`assign_section_codes`].
#[expect(
    clippy::type_complexity,
    reason = "one query term per section kind the code assignment reads"
)]
fn assign_ship_codes(
    commands: &mut Commands,
    ship: Entity,
    design: Option<&ShipDesignSections>,
    q_sections: &Query<
        (
            Entity,
            &ChildOf,
            Option<&SectionCode>,
            Option<&EntityId>,
            Option<&SectionClass>,
            Has<HullSectionMarker>,
            Has<ControllerSectionMarker>,
            Has<ThrusterSectionMarker>,
            Has<TurretSectionMarker>,
            Has<TorpedoSectionMarker>,
        ),
        With<SectionMarker>,
    >,
) {
    // The highest index already handed out per kind, so new sections continue the
    // sequence rather than colliding.
    let mut next: [u32; KIND_COUNT] = [0; KIND_COUNT];

    let mut unassigned: Vec<(Entity, SectionClass, String)> = Vec::new();
    for (entity, child, code, id, class, hull, controller, thruster, turret, torpedo) in q_sections
    {
        if child.0 != ship {
            continue;
        }
        let Some(kind) =
            section_kind_from_markers(class, hull, controller, thruster, turret, torpedo)
        else {
            continue;
        };
        if let Some(code) = code {
            if let Some(index) = code
                .0
                .rsplit('-')
                .next()
                .and_then(|tail| tail.parse::<u32>().ok())
            {
                let slot = &mut next[kind_index(kind)];
                *slot = (*slot).max(index);
            }
        } else if let Some(code) = design
            .zip(id)
            .and_then(|(design, id)| design_section_code(design, &id.0))
        {
            commands.entity(entity).insert(SectionCode(code));
        } else {
            // Sort key: the stable authored id, so indices are deterministic across
            // runs regardless of ECS iteration order.
            let sort_key = id
                .map(|id| id.0.clone())
                .unwrap_or_else(|| format!("{entity:?}"));
            unassigned.push((entity, kind, sort_key));
        }
    }
    if unassigned.is_empty() {
        return;
    }
    unassigned.sort_by(|a, b| a.2.cmp(&b.2));
    for (entity, kind, _) in unassigned {
        let slot = &mut next[kind_index(kind)];
        *slot += 1;
        commands
            .entity(entity)
            .insert(SectionCode(format!("{}-{}", code_prefix(kind), *slot)));
    }
}

/// A live player-ship section resolved for the Ship pane: its code, kind, name,
/// placement (its LOCAL transform relative to the ship root - the schematic scene
/// is anchored at the origin, so blocks AND their projected blips both live in
/// this local/scene space, independent of where the ship is flying in world
/// space), authored half-extents and integrity.
#[derive(Clone)]
pub struct ShipSectionView {
    /// The section's entity.
    pub entity: Entity,
    /// The section's [`SectionCode`] (`HULL-3`).
    pub code: String,
    /// What the section is.
    pub kind: SectionClass,
    /// The section's display name, or its code when it has none.
    pub name: String,
    /// The section's transform in its ship's local space.
    pub local: Transform,
    /// Half the authored collider size, in engine units.
    pub half_extents: Vec3,
    /// The section's mass ([`SectionCollider::mass`] of its collider).
    pub(crate) mass: f32,
    pub(crate) link_points: Vec<LinkPoint>,
    pub(crate) health: Option<Health>,
    pub(crate) bindings: Option<Vec<InputSource>>,
    /// A thruster with no key of its own: the Main Drive fires it, through
    /// the flight computer's allocation. Its `bindings` are empty.
    pub(crate) main_drive: bool,
    pub(crate) inactive: bool,
    pub(crate) zero_health: bool,
    pub(crate) disabled: bool,
}

impl ShipSectionView {
    /// The section's player binding as the panel's Control row reads it:
    /// its sources, the live Main Drive keys in `bindings` for a thruster
    /// with no key of its own (`Main Drive: W / Space`), `UNBOUND` for a
    /// weapon or tool with none, or `None` for a section that takes no
    /// player input.
    pub fn binding_text(&self, bindings: &InputBindings) -> Option<String> {
        if self.main_drive {
            return Some(match bindings.get(MAIN_DRIVE_ACTION) {
                Some(drive) => format!("{}: {}", drive.label, drive.keyboard_display()),
                None => panic!("the input table has no {MAIN_DRIVE_ACTION} action"),
            });
        }
        self.bindings.as_ref().map(|bindings| {
            if bindings.is_empty() {
                return "UNBOUND".to_string();
            }
            // Every source has a label - the fallback that printed a `Binding`
            // debug string went with the type that could fail to name one.
            bindings
                .iter()
                .map(InputSource::label)
                .collect::<Vec<_>>()
                .join(" / ")
        })
    }

    /// The integrity fraction in `0..=1`, or `None` when the section has no health
    /// component / zero max.
    pub(crate) fn integrity(&self) -> Option<f32> {
        self.health
            .as_ref()
            .filter(|h| h.max > 0.0)
            .map(|h| (h.current.max(0.0) / h.max).clamp(0.0, 1.0))
    }

    /// A one-word status: neutralized / critical / degraded / nominal.
    pub(crate) fn status(&self) -> &'static str {
        if self.inactive || self.zero_health {
            return "neutralized";
        }
        match self.integrity() {
            Some(f) if f <= 0.25 => "critical",
            Some(f) if f <= 0.7 => "degraded",
            _ => "nominal",
        }
    }

    /// The theme colour of this status on the badge pip and condition bar.
    pub(crate) fn status_color(&self) -> UiColorType {
        match self.status() {
            "nominal" => UiColorType::Nominal,
            "degraded" => UiColorType::Accent,
            "critical" => UiColorType::Danger,
            _ => UiColorType::TextMuted,
        }
    }
}

/// System-param that enumerates the live sections of the player ship, or of
/// the [`ShipViewSubject`] while there is one, into [`ShipSectionView`]s.
/// Shared by the Ship pane's scene builder, panel and interaction systems.
#[derive(SystemParam)]
pub struct ShipSections<'w, 's> {
    pub(crate) player: Query<
        'w,
        's,
        (Entity, Option<&'static Name>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    subject: Res<'w, ShipViewSubject>,
    roots: Query<'w, 's, (Entity, Option<&'static Name>), With<SpaceshipRootMarker>>,
    pub(crate) sections: Query<
        'w,
        's,
        (
            Entity,
            &'static ChildOf,
            &'static SectionCode,
            Option<&'static Name>,
            &'static Transform,
            Option<&'static SectionCollider>,
            Option<&'static SectionLinkPoints>,
            Option<&'static Health>,
            // Nested so the whole row stays under the 15-item query-tuple cap.
            SectionKindQuery,
            SectionBindingQuery,
            (
                Has<SectionInactiveMarker>,
                Has<HealthZeroMarker>,
                Has<IntegrityDisabledMarker>,
            ),
        ),
        With<SectionMarker>,
    >,
}

/// The class + kind-marker columns needed to classify a section, grouped so the
/// enclosing section query stays within the query-tuple size limit.
pub(crate) type SectionBindingQuery = (
    Option<&'static SpaceshipThrusterInputBinding>,
    Option<&'static SpaceshipTurretInputBinding>,
    Option<&'static SpaceshipTorpedoInputBinding>,
    Option<&'static SpaceshipRailgunInputBinding>,
    Option<&'static SpaceshipMiningInputBinding>,
);

pub(crate) type SectionKindQuery = (
    Option<&'static SectionClass>,
    Has<HullSectionMarker>,
    Has<ControllerSectionMarker>,
    Has<ThrusterSectionMarker>,
    Has<TurretSectionMarker>,
    Has<TorpedoSectionMarker>,
);

impl ShipSections<'_, '_> {
    pub(crate) fn ship(&self) -> Option<(Entity, Option<String>)> {
        let ship = match self.subject.hull() {
            Some(hull) => self.roots.get(hull).ok(),
            None => self.player.single().ok(),
        };
        ship.map(|(e, name)| (e, name.map(|n| n.as_str().to_string())))
    }

    /// Whether the view takes no edit: it shows a hull other than the
    /// player ship ([`ShipSubjectType`]).
    pub fn read_only(&self) -> bool {
        self.subject.0 != ShipSubjectType::Player
    }

    /// The view's subject.
    pub(crate) fn subject(&self) -> ShipSubjectType {
        self.subject.0
    }

    /// Whether the subject changed since this system last ran.
    pub(crate) fn subject_changed(&self) -> bool {
        self.subject.is_changed()
    }

    /// Collect the live sections, sorted by code for a stable order.
    pub fn collect(&self) -> Vec<ShipSectionView> {
        let Some((ship, _)) = self.ship() else {
            return Vec::new();
        };
        let mut views: Vec<ShipSectionView> = self
            .sections
            .iter()
            .filter(|(_, child, ..)| child.0 == ship)
            .filter_map(
                |(
                    entity,
                    _,
                    code,
                    name,
                    local,
                    collider,
                    link_points,
                    health,
                    (class, hull, controller, thruster, turret, torpedo),
                    (
                        thruster_bindings,
                        turret_bindings,
                        torpedo_bindings,
                        railgun_bindings,
                        mining_bindings,
                    ),
                    (inactive, zero_health, disabled),
                )| {
                    let kind = section_kind_from_markers(
                        class, hull, controller, thruster, turret, torpedo,
                    )?;
                    Some(ShipSectionView {
                        entity,
                        code: code.0.clone(),
                        kind,
                        name: name
                            .map(|n| n.as_str().to_string())
                            .unwrap_or_else(|| code.0.clone()),
                        local: *local,
                        half_extents: collider.copied().unwrap_or_default().aabb_half_extents(),
                        mass: collider.copied().unwrap_or_default().mass(),
                        link_points: link_points
                            .map(|points| points.0.clone())
                            .unwrap_or_default(),
                        health: health.cloned(),
                        main_drive: kind == SectionClass::Thruster && thruster_bindings.is_none(),
                        bindings: thruster_bindings
                            .map(|bindings| bindings.0.clone())
                            .or_else(|| turret_bindings.map(|bindings| bindings.0.clone()))
                            .or_else(|| torpedo_bindings.map(|bindings| bindings.0.clone()))
                            .or_else(|| railgun_bindings.map(|bindings| bindings.0.clone()))
                            .or_else(|| mining_bindings.map(|bindings| bindings.0.clone()))
                            // A weapon or tool fires only on a binding, so one
                            // with none reads UNBOUND and Rebind gives it one;
                            // a thruster with none fires on the Main Drive.
                            .or_else(|| takes_a_player_binding(kind).then(Vec::new)),
                        inactive,
                        zero_health,
                        disabled,
                    })
                },
            )
            .collect();
        views.sort_by(|a, b| a.code.cmp(&b.code));
        views
    }

    /// Resolve a code (case-insensitive) to its section view, for the tests.
    #[cfg(test)]
    pub(crate) fn resolve(&self, code: &str) -> Option<ShipSectionView> {
        let wanted = code.to_ascii_uppercase();
        self.collect()
            .into_iter()
            .find(|view| view.code.eq_ignore_ascii_case(&wanted))
    }
}

/// Whether a section of `kind` takes a player binding, so Rebind offers it
/// one: a weapon or a mining emitter, which do nothing without one, and a
/// thruster, which fires on the Main Drive until it has a key of its own.
pub(crate) fn takes_a_player_binding(kind: SectionClass) -> bool {
    kind.is_weapon() || matches!(kind, SectionClass::Mining | SectionClass::Thruster)
}

/// The flight rig action a thruster with no key of its own fires on.
const MAIN_DRIVE_ACTION: &str = "main_drive";

/// Whether Repair is valid for a section. Uses the same
/// [`plan_plate_repair`] check as [`start_plate_repair`], so the panel
/// button never disagrees with the handler.
pub(crate) struct PanelActions {
    pub(crate) repair_enabled: bool,
}

impl PanelActions {
    /// The no-selection state: nothing actionable.
    pub(crate) fn none() -> Self {
        Self {
            repair_enabled: false,
        }
    }
}

/// The hull plates in `inventory` that no running repair job of `jobs` has
/// queued: the stock a new plate job may take.
pub(crate) fn free_plates(inventory: &ShipInventory, jobs: Option<&ShipRepairJobs>) -> u32 {
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    match jobs {
        Some(jobs) => jobs.free_hold(inventory).count(&plate),
        None => inventory.count(&plate),
    }
}

/// The maximum whole-plate request supported by current integrity and stock.
pub(crate) fn plate_repair_limit(health: Option<&Health>, disabled: bool, stock: u32) -> u32 {
    let Some(health) = health.filter(|health| health.max > 0.0 && health.current > 0.0) else {
        return 0;
    };
    if disabled || health.current >= health.max {
        return 0;
    }
    stock.min(((health.max - health.current) / HULL_PLATE_HEALTH).ceil() as u32)
}

/// The panel state for a selected whole-plate request against live stock.
pub(crate) fn panel_action_state(
    view: &ShipSectionView,
    requested_plates: u32,
    stock: u32,
) -> PanelActions {
    PanelActions {
        repair_enabled: plan_plate_repair(
            view.health.as_ref(),
            view.disabled,
            requested_plates,
            stock,
        )
        .is_ok(),
    }
}

/// A request to start a plate repair job on a player-ship section, raised by
/// the pane's repair key and panel button.
#[derive(Message, Clone, Copy, Debug)]
pub struct SectionRepairCommand {
    /// The target section entity.
    pub target: Entity,
    /// Exact whole plates selected when the command was raised.
    pub requested_plates: u32,
}

/// Start a plate repair job on a section by the [`plan_plate_repair`] rule,
/// or `None`: a refusal changes nothing. `free_plates` is the plates no running job has queued
/// ([`ShipRepairJobs::free_hold`]), and `busy` is true while the section
/// already has a job. The job spends nothing now: the repair job tick fits
/// one plate per [`PLATE_REPAIR_SECS`] while the game clock runs.
pub(crate) fn start_plate_repair(
    code: &str,
    section: Entity,
    health: Option<&Health>,
    disabled: bool,
    busy: bool,
    requested_plates: u32,
    free_plates: u32,
) -> Option<RepairJob> {
    if busy {
        return None;
    }
    let repair = plan_plate_repair(health, disabled, requested_plates, free_plates).ok()?;
    Some(RepairJob::plates(section, code.to_string(), repair.plates))
}
