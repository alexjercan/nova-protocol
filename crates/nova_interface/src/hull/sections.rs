//! What the Hull pane knows about a section: its stable code, its
//! description, and the [`HullSectionView`] that renders integrity and status
//! from live components.
//!
//! Codes are assigned per damage class and held by design section id
//! ([`ShipSectionCodes`]), so a typed code keeps meaning the same section.
//!
//! Touch this module when adding a section fact the Hull pane displays.

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

use avian3d::prelude::ColliderDensity;
use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_input::prelude::{BindingChip, InputBindings, InputSource};
use nova_ship::prelude::*;
use nova_ui::theme::UiColorType;

use crate::{icons::SectionIconType, terminal::section_kind_from_markers};

/// The alpha of a `family` block's fill in `tone`: the family's
/// [`SectionIconType::block_alpha`], except that a damaged or critical hull
/// plate is denser, so its yellow and red read apart.
pub(super) fn block_fill_alpha(family: SectionIconType, tone: UiColorType) -> f32 {
    match (family, tone) {
        (SectionIconType::Hull, UiColorType::Accent | UiColorType::Danger) => 0.35,
        _ => family.block_alpha(),
    }
}

/// A short, stable, human-readable handle for a ship section (`HULL-3`, `PDC-1`),
/// the label identity the Hull pane uses.
/// Assigned per session by `assign_section_codes` from the section kind + a
/// stable index; the underlying grid `EntityId` stays the section's real identity.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct SectionCode(pub String);

/// What the Hull view shows: the hull the player controls, or a hull the
/// Ships pane's Info shows read-only.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum HullSubjectType {
    /// The hull the player controls, ship or station, with every edit.
    #[default]
    Player,
    /// Another live hull, the player's own, a hire or an offer, that the
    /// Ships pane's Info shows read-only, control staying put. Info sets it
    /// and the Ships pane's `end_hull_info` ends it when the
    /// Hull pane closes. The view turns, zooms and selects as usual, and
    /// every edit is off: no Catalogue, no part in hand, no Delete, Rebind
    /// or Repair, no lost sections and no station outlines.
    Info(Entity),
}

/// The Hull view's subject ([`HullSubjectType`]).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HullViewSubject(pub HullSubjectType);

impl HullViewSubject {
    /// The hull shown in place of the controlled hull, if any.
    pub fn hull(&self) -> Option<Entity> {
        match self.0 {
            HullSubjectType::Player => None,
            HullSubjectType::Info(hull) => Some(hull),
        }
    }
}

/// Run condition: the Hull view shows the controlled hull, so its edits
/// apply.
pub(crate) fn hull_view_editable(subject: Res<HullViewSubject>) -> bool {
    subject.0 == HullSubjectType::Player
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

/// The code of every section of a ship's design, live or lost, by design
/// section id. [`assign_section_codes`] holds it on the ship root, so a
/// section keeps its code while it is lost, after a rebuild and after another
/// section leaves the design. It is not saved: a ship that loads or thaws
/// codes its design in id order.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShipSectionCodes(BTreeMap<String, String>);

impl ShipSectionCodes {
    /// The codes of `design` after `held`: `held` itself while it codes
    /// exactly the design's sections. Otherwise new codes, where a section
    /// keeps the code `held` gives it and each other takes, in id order, the
    /// lowest index of its class that no section holds.
    pub(crate) fn of<'a>(held: Option<&'a Self>, design: &ShipDesignSections) -> Cow<'a, Self> {
        if let Some(held) = held.filter(|held| held.covers(design)) {
            return Cow::Borrowed(held);
        }
        let classes: BTreeMap<&str, SectionClass> = design
            .0
            .iter()
            .map(|section| (section.id.as_str(), section.config.kind.class()))
            .collect();
        let mut codes = held.cloned().unwrap_or_default();
        codes.0.retain(|id, _| classes.contains_key(id.as_str()));
        let taken: BTreeSet<String> = codes.0.values().cloned().collect();
        let mut next = [1; KIND_COUNT];
        for (id, class) in classes {
            if !codes.0.contains_key(id) {
                let code = free_code(&taken, class, &mut next[kind_index(class)]);
                codes.0.insert(id.to_string(), code);
            }
        }
        Cow::Owned(codes)
    }

    /// Whether these code every section of `design` and no other. A design's
    /// ids are unique.
    fn covers(&self, design: &ShipDesignSections) -> bool {
        self.0.len() == design.0.len()
            && design
                .0
                .iter()
                .all(|section| self.0.contains_key(&section.id))
    }

    /// The code of design section `id`.
    pub(crate) fn get(&self, id: &str) -> Option<&str> {
        self.0.get(id).map(String::as_str)
    }

    /// The code of `class` with the lowest index no section holds.
    pub(crate) fn free(&self, class: SectionClass) -> String {
        free_code(&self.0.values().cloned().collect(), class, &mut 1)
    }
}

/// The code of `class` at the first index from `next` that `taken` lacks.
/// Moves `next` past it.
fn free_code(taken: &BTreeSet<String>, class: SectionClass, next: &mut u32) -> String {
    loop {
        let code = format!("{}-{next}", code_prefix(class));
        *next += 1;
        if !taken.contains(&code) {
            return code;
        }
    }
}

/// The code of design section `id` by design order: its class prefix and its
/// index among the design's sections of that class in id order
/// ([`ShipDesignSections::class_index`]). A ship that holds no codes yet shows
/// these; the Hull view of the player ship reads its held codes instead.
pub fn design_section_code(design: &ShipDesignSections, id: &str) -> Option<String> {
    design
        .class_index(id)
        .map(|(class, index)| format!("{}-{index}", code_prefix(class)))
}

/// A hull the player leaves drops its sections' [`SectionCode`]s, which label
/// only the flown or shown hull. Its root keeps its [`ShipSectionCodes`], so
/// [`assign_section_codes`] gives each section the same code when the hull is
/// flown or shown again.
pub(crate) fn drop_section_codes_of_hull_left(
    remove: On<Remove<PlayerSpaceshipMarker>>,
    mut commands: Commands,
    q_children: Query<&Children>,
    q_coded: Query<(), With<SectionCode>>,
) {
    for section in q_children.iter_descendants(remove.entity) {
        if q_coded.contains(section) {
            commands.entity(section).try_remove::<SectionCode>();
        }
    }
}

/// Assign a stable [`SectionCode`] to every section of the player ship, and of
/// the [`HullViewSubject`] while there is one, that lacks one.
/// Runs as a system (not an `Add` observer) so it sees sections inserted by the
/// deferred spawn inside the ship-root `Add` observer
/// (`require-default-lands-after-root-add-observer`). Existing codes are never
/// reassigned. A ship with a design holds its [`ShipSectionCodes`], and a
/// section of the design takes its code from them, so a rebuilt section gets
/// its old code back. A section of a hand-built ship with no design takes the
/// next free index for its kind.
#[expect(
    clippy::type_complexity,
    reason = "one query term per section kind the code assignment reads"
)]
pub(crate) fn assign_section_codes(
    mut commands: Commands,
    q_player: Query<
        (
            Entity,
            Option<&ShipDesignSections>,
            Option<&ShipSectionCodes>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    subject: Res<HullViewSubject>,
    q_subject: Query<
        (
            Entity,
            Option<&ShipDesignSections>,
            Option<&ShipSectionCodes>,
        ),
        With<SpaceshipRootMarker>,
    >,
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
    for (ship, design, held) in player.into_iter().chain(shown) {
        let codes = design.map(|design| ShipSectionCodes::of(held, design));
        assign_hull_codes(&mut commands, ship, codes.as_deref(), &q_sections);
        // Owned only while the root holds no codes for this design.
        if let Some(Cow::Owned(codes)) = codes {
            commands.entity(ship).insert(codes);
        }
    }
}

/// Assign the missing [`SectionCode`]s of `ship`'s sections, see
/// [`assign_section_codes`].
#[expect(
    clippy::type_complexity,
    reason = "one query term per section kind the code assignment reads"
)]
fn assign_hull_codes(
    commands: &mut Commands,
    ship: Entity,
    codes: Option<&ShipSectionCodes>,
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
        } else if let Some(code) = codes.zip(id).and_then(|(codes, id)| codes.get(&id.0)) {
            commands
                .entity(entity)
                .insert(SectionCode(code.to_string()));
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

/// A live player-ship section resolved for the Hull pane: its code, kind, name,
/// placement (its LOCAL transform relative to the ship root - the schematic scene
/// is anchored at the origin, so blocks AND their projected blips both live in
/// this local/scene space, independent of where the ship is flying in world
/// space), authored half-extents and integrity.
#[derive(Clone)]
pub struct HullSectionView {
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
    /// The section's mass, in tonnes: its collider's volume times its
    /// density, as avian weighs it.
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
    pub(crate) repair_rule: (ItemDesignId, f32, f32),
}

impl HullSectionView {
    /// The section's player binding as the panel's Control row draws it, a
    /// keycap per chip: its sources, the live Main Drive keys in `bindings`
    /// for a thruster with no key of its own, no chip for a weapon or tool
    /// with none (the row reads Unbound), or `None` for a section that takes
    /// no player input.
    ///
    /// # Panics
    ///
    /// Panics if `bindings` has no Main Drive action.
    pub fn binding_chips(&self, bindings: &InputBindings) -> Option<Vec<BindingChip>> {
        if self.main_drive {
            return Some(match bindings.get(MAIN_DRIVE_ACTION) {
                Some(drive) => drive.keyboard_chips(),
                None => panic!("the input table has no {MAIN_DRIVE_ACTION} action"),
            });
        }
        self.bindings.as_ref().map(|bindings| {
            bindings
                .iter()
                .map(|source| BindingChip {
                    text: source.readout_label(),
                    glyph: Some(source.glyph_label()),
                })
                .collect()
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

    /// A one-word status. `neutralized` is an inactive or zero-health section,
    /// `critical` a quarter of its integrity or less, `degraded` anything else
    /// under full, and `nominal` full or unknown integrity.
    pub(crate) fn status(&self) -> &'static str {
        if self.inactive || self.zero_health {
            return "neutralized";
        }
        match self.integrity() {
            Some(f) if f <= 0.25 => "critical",
            Some(f) if f < 1.0 => "degraded",
            _ => "nominal",
        }
    }

    /// The theme colour of this status on the condition bar.
    pub(crate) fn status_color(&self) -> UiColorType {
        match self.status() {
            "nominal" => UiColorType::Nominal,
            "degraded" => UiColorType::Accent,
            "critical" => UiColorType::Danger,
            _ => UiColorType::TextMuted,
        }
    }

    /// The theme role of the block fill: [`Self::status_color`], except that
    /// a nominal section takes `Text`, the colour each theme draws its own
    /// readouts in.
    pub(crate) fn block_color(&self) -> UiColorType {
        match self.status() {
            "nominal" => UiColorType::Text,
            _ => self.status_color(),
        }
    }

    /// The theme role of the badge pip: [`Self::status_color`], except that a
    /// neutralized section takes `Shadow`, as a lost one does.
    pub(crate) fn pip_color(&self) -> UiColorType {
        match self.status() {
            "neutralized" => UiColorType::Shadow,
            _ => self.status_color(),
        }
    }
}

/// System-param that enumerates the live sections of the player ship, or of
/// the [`HullViewSubject`] while there is one, into [`HullSectionView`]s.
/// Shared by the Hull pane's scene builder, panel and interaction systems.
#[derive(SystemParam)]
pub struct HullSections<'w, 's> {
    pub(crate) player: Query<
        'w,
        's,
        (Entity, Option<&'static Name>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    subject: Res<'w, HullViewSubject>,
    repair_rules: Option<Res<'w, GameHullRepairs>>,
    repair_sections: Query<'w, 's, &'static SectionBuildConfig>,
    roots: Query<'w, 's, (Entity, Option<&'static Name>), With<SpaceshipRootMarker>>,
    stations: Query<'w, 's, (), With<StationMarker>>,
    pub(crate) sections: Query<
        'w,
        's,
        (
            Entity,
            &'static ChildOf,
            &'static SectionCode,
            Option<&'static Name>,
            &'static Transform,
            // Avian reads a missing density as its default 1.0, so the view
            // does too.
            (
                Option<&'static SectionCollider>,
                Option<&'static ColliderDensity>,
            ),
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

impl HullSections<'_, '_> {
    pub(crate) fn ship(&self) -> Option<(Entity, Option<String>)> {
        let ship = match self.subject.hull() {
            Some(hull) => self.roots.get(hull).ok(),
            None => self.player.single().ok(),
        };
        ship.map(|(e, name)| (e, name.map(|n| n.as_str().to_string())))
    }

    /// Whether the view takes no edit: it shows a hull other than the
    /// player ship ([`HullSubjectType`]).
    pub fn read_only(&self) -> bool {
        self.subject.0 != HullSubjectType::Player
    }

    /// Whether the shown hull is a station.
    pub(crate) fn shows_station(&self) -> bool {
        self.ship()
            .is_some_and(|(hull, _)| self.stations.contains(hull))
    }

    /// Whether the subject changed since this system last ran.
    pub(crate) fn subject_changed(&self) -> bool {
        self.subject.is_changed()
    }

    /// Collect the live sections, sorted by code for a stable order.
    pub fn collect(&self) -> Vec<HullSectionView> {
        let Some((ship, _)) = self.ship() else {
            return Vec::new();
        };
        let mut views: Vec<HullSectionView> = self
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
                    (collider, density),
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
                    Some(HullSectionView {
                        entity,
                        code: code.0.clone(),
                        kind,
                        name: name
                            .map(|n| n.as_str().to_string())
                            .unwrap_or_else(|| code.0.clone()),
                        local: *local,
                        half_extents: collider.copied().unwrap_or_default().aabb_half_extents(),
                        mass: collider.copied().unwrap_or_default().volume()
                            * density.copied().unwrap_or_default().0,
                        link_points: link_points
                            .map(|points| points.0.clone())
                            .unwrap_or_default(),
                        health: health.cloned(),
                        repair_rule: resolve_repair_rule(
                            self.repair_sections
                                .get(entity)
                                .map_or("", |config| &config.0.base.id),
                            self.repair_rules.as_deref(),
                        ),
                        main_drive: kind == SectionClass::Thruster && thruster_bindings.is_none(),
                        bindings: thruster_bindings
                            .map(|bindings| bindings.0.clone())
                            .or_else(|| turret_bindings.map(|bindings| bindings.0.clone()))
                            .or_else(|| torpedo_bindings.map(|bindings| bindings.0.clone()))
                            .or_else(|| railgun_bindings.map(|bindings| bindings.0.clone()))
                            .or_else(|| mining_bindings.map(|bindings| bindings.0.clone()))
                            // A weapon or tool fires only on a binding, so one
                            // with none reads Unbound and Rebind gives it one;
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
    pub(crate) fn resolve(&self, code: &str) -> Option<HullSectionView> {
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
pub(crate) fn free_plates(
    inventory: &ShipInventory,
    jobs: Option<&ShipRepairJobs>,
    plate: &ItemDesignId,
) -> u32 {
    match jobs {
        Some(jobs) => jobs.free_hold(inventory).count(plate),
        None => inventory.count(plate),
    }
}

/// The maximum whole-plate request supported by current integrity and stock.
pub(crate) fn plate_repair_limit(
    health: Option<&Health>,
    disabled: bool,
    stock: u32,
    repair_health: f32,
) -> u32 {
    let Some(health) = health.filter(|health| health.max > 0.0 && health.current > 0.0) else {
        return 0;
    };
    if disabled || health.current >= health.max {
        return 0;
    }
    stock.min(((health.max - health.current) / repair_health).ceil() as u32)
}

/// The panel state for a selected whole-plate request against live stock.
pub(crate) fn panel_action_state(
    view: &HullSectionView,
    requested_plates: u32,
    stock: u32,
) -> PanelActions {
    PanelActions {
        repair_enabled: plan_plate_repair(
            view.health.as_ref(),
            view.disabled,
            requested_plates,
            stock,
            view.repair_rule.1,
        )
        .is_ok(),
    }
}

/// Start a plate repair job on live section `entity`, design id `section`,
/// by the [`plan_plate_repair`] rule, or `None`: a refusal changes nothing.
/// `free_plates` is the plates no job claims
/// ([`ShipRepairJobs::free_hold`]), and `busy` is true while the section
/// already has a job. The job spends nothing now: the repair job tick fits
/// one unit per authored interval while the game clock runs.
#[expect(
    clippy::too_many_arguments,
    reason = "the section's ids, its state and the plates asked and free"
)]
pub(crate) fn start_plate_repair(
    code: &str,
    section: &str,
    entity: Entity,
    health: Option<&Health>,
    disabled: bool,
    busy: bool,
    requested_plates: u32,
    free_plates: u32,
    rule: (ItemDesignId, f32, f32),
) -> Option<RepairJob> {
    if busy {
        return None;
    }
    let repair = plan_plate_repair(health, disabled, requested_plates, free_plates, rule.1).ok()?;
    Some(RepairJob::plates(
        section.to_string(),
        entity,
        code.to_string(),
        repair.plates,
        rule,
    ))
}
