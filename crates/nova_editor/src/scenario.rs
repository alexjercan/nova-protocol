//! The scenario the editor hands off to on Play: an open range for the ship
//! you just built, and the DEFAULT WORLD a new document is seeded with.
//!
//! It is a SANDBOX, so it deliberately has no win: one standing objective that
//! never completes, no chapter to chain into, and the only outcome is your own
//! death - which offers a retry of this same range. F1 is the way out.
//!
//! ENGINE UNITS in this layout. The positions, radii and reaches below are
//! world units - one is 10 m - because they are checked against the editor
//! stage's own geometry and against avian-derived figures (an SOI radius, a
//! noise-displaced body radius). They cross into the authored register once,
//! where the scenario config is built, through `Meters::from_engine` /
//! `Meters3::from_engine`; nothing here does the arithmetic by hand. A figure
//! that is NOT checked against the stage is simply authored in meters, with no
//! crossing at all.
//!
//! What is out there: two seeded rock belts, a corridor of inert target hulks
//! to shoot, three DORMANT pickets that only fight once you paint or crowd
//! them (the farthest of which mounts the spinal lance), two beacons that swap the sky, one planetoid parked far enough away to
//! be scenery rather than a wall (see [`PLANETOID_POSITION`]), and the light
//! rig that makes any of it visible.
//!
//! The split down the middle of this file is the LOWERING CONVENTION, and it
//! now has only one thing on the far side of it. The objects are LAYOUT and
//! become editor nodes ([`default_world_objects`] seeds them, [`lower_objects`]
//! reads them back); the belts, the trip spheres, the wake handlers and the
//! outcome are the SCRIPT and are seeded the same way ([`default_script`] seeds
//! them, [`crate::event`] reads them back). What stays derived is the one
//! handler that SPAWNS the world: it is the layout written as an action list,
//! and a copy of it in the tree could disagree with the tree.

use std::collections::{BTreeMap, HashSet};

use bevy::prelude::*;
use nova_assets::{draft::prelude::AssetDraft, mod_refs::prelude::rewrite_refs};
use nova_events::units::prelude::*;
use nova_gameplay::prelude::{
    default_comms_accent, Allegiance, AssetRef, DamageType, SectionClass, ShipInventoryStock,
};
use nova_input::prelude::InputSource;
use nova_scenario::prelude::*;
use nova_ship::prelude::{GameSections, SectionConfigPatch, SectionKind, TargetingSettings};

use crate::{
    asset_index::prelude::AssetIndex,
    event::{named_ids, NamedIds, ScriptNodes},
    node::{
        objects_of, sections_of, EditContext, NodeId, ObjectNodes, ScenarioNode, SectionNodes,
        ShipDriver, ShipNode, AMMO_DRY_SOUND, ASTEROID_TEXTURE, DESTROY_SOUND, KILL_CONFIRM_SOUND,
        LOCK_OFF_SOUND, LOCK_ON_SOUND, RADAR_DENY_SOUND, RADAR_RETARGET_SOUND, RCS_LOOP_SOUND,
        SAFETY_ON_SOUND, SHIP_COLLAPSE_SOUND, TORPEDO_CLOSING_SOUND, WARN_HULL_SOUND,
        WARN_LOCK_SOUND,
    },
    project::{ids::design_id, ModProject},
    station::{self, station_design_id, StationCatalogs, StationStock},
};

/// What the open document calls its own range.
///
/// It is not a scenario the game publishes: no bundle carries it, nothing
/// registers it at load, and the Scenarios picker never sees it. It is the id
/// the Play hand-off lowers the document into, and the name a seeded retry uses
/// for "this range again" ([`retarget_retries`] rewrites it to whatever id a
/// save is written under).
///
/// [`setup_scenario`] puts the lowered range in [`GameScenarios`] for the life
/// of the Play session, because the queued retry resolves its id there. Leaving
/// gameplay restarts the content merge, which rebuilds the registry from files
/// alone and drops this id with no help from anything here.
pub(crate) const SANDBOX_ID: &str = "editor_sandbox";
/// The player ship's scenario id, referenced by every handler that scopes to
/// the player and by the editor's input mapping.
pub(crate) const PLAYER_ID: &str = "player_spaceship";

/// The planetoid: far enough that it reads as a destination.
///
/// The spawn must sit outside both its body and its well: a player spawned
/// inside the sphere of influence falls in on its own. Both are derived from
/// authored data, so `the_spawn_is_clear_of_the_planetoid` recomputes them
/// rather than trusting this comment.
const PLANETOID_POSITION: Vec3 = Vec3::new(-560.0, -110.0, -380.0);
/// Mean planetoid radius; the surface is
/// [`PlanetConfig::body_radius`], this plus the barren relief.
const PLANETOID_RADIUS: Meters = Meters(600.0);
/// Planetoid mass parameter, authored by the REACH it buys:
/// `mu = soi_cutoff_accel * soi^2` at the shipped 0.25 cutoff gives a 400u
/// sphere of influence - a well the player can go looking for, and cannot fall
/// into by accident from the spawn.
const PLANETOID_MASS: f32 = 40_000.0;
/// Pinned surface, so the planetoid draws the same world every load.
const PLANETOID_SEED: u32 = 20_260_815;

/// The inert hulks, port-forward of the spawn: a corridor of things to shoot
/// that shoot back at nobody. Clear of both belt boxes by construction.
const HULK_POSITIONS: [Vec3; 5] = [
    Vec3::new(-60.0, 20.0, -170.0),
    Vec3::new(-140.0, -25.0, -240.0),
    Vec3::new(-70.0, 50.0, -300.0),
    Vec3::new(-200.0, 15.0, -360.0),
    Vec3::new(-95.0, -55.0, -430.0),
];

/// One dormant picket: where it sits, how far its proximity trip reaches, and
/// the callsign it answers on when it wakes.
struct Picket {
    id: &'static str,
    name: &'static str,
    callsign: &'static str,
    position: Vec3,
    /// Radius of the sphere that wakes it when the player flies in.
    trip_radius: f32,
    /// Carries the spinal lance as well as the shared PDC.
    ///
    /// One picket, not three: a lance is a telegraphed 1.5 s charge followed
    /// by a shot that guts whatever the bore was on, and meeting three of
    /// them at once is a range that kills you for exploring it.
    spinal: bool,
}

/// The three pickets. They spawn NEUTRAL with a live AI pilot, which is what
/// makes them dormant rather than scripted-asleep: the AI's target acquisition
/// only considers `HostilityType::Hostile` contacts, and a neutral ship has none.
/// Flipping the allegiance is the whole wake-up.
const PICKETS: [Picket; 3] = [
    Picket {
        id: "picket_warden",
        name: "Picket Warden",
        callsign: "Warden",
        position: Vec3::new(520.0, -45.0, -290.0),
        trip_radius: 150.0,
        spinal: false,
    },
    Picket {
        id: "picket_sentinel",
        name: "Picket Sentinel",
        callsign: "Sentinel",
        position: Vec3::new(-300.0, 70.0, -680.0),
        trip_radius: 150.0,
        spinal: false,
    },
    Picket {
        id: "picket_lance",
        name: "Picket Lance",
        callsign: "Lance",
        position: Vec3::new(-20.0, 130.0, -740.0),
        trip_radius: 170.0,
        spinal: true,
    },
];

/// One rock belt: a seeded box of asteroids.
struct Belt {
    id_prefix: &'static str,
    name: &'static str,
    seed: u64,
    count: u32,
    min: Vec3,
    max: Vec3,
    radius: (f32, f32),
    /// Centre-to-centre clearance. Sized on the widest two rocks side by side
    /// (`radius.1 * ASTEROID_GEOMETRIC_FACTOR_MAX`, doubled): overlapping
    /// dynamic bodies are shoved apart on the first physics step hard enough
    /// to damage each other. `ScatterObjects` measures against every body
    /// scattered so far, this scenario's earlier belts included, so the two
    /// boxes may abut.
    separation: f32,
}

/// The belts, as boxes rather than rings so the hand-placed hulks, pickets and
/// beacons can be kept out of them by inspection - which
/// `hand_placed_bodies_stay_out_of_the_belts` then checks.
const BELTS: [Belt; 2] = [
    Belt {
        id_prefix: "shallow_rock_",
        name: "Shallow Rock",
        seed: 0x5A11_0B37,
        count: 30,
        min: Vec3::new(70.0, -50.0, -440.0),
        max: Vec3::new(430.0, 50.0, -40.0),
        radius: (1.0, 3.0),
        separation: 45.0,
    },
    Belt {
        id_prefix: "deep_rock_",
        name: "Deep Rock",
        seed: 0xDEE9_0C11,
        count: 34,
        min: Vec3::new(-140.0, -60.0, -840.0),
        max: Vec3::new(440.0, 60.0, -540.0),
        radius: (1.5, 4.0),
        separation: 55.0,
    },
];

/// One sky beacon: fly through it and the cubemap changes.
struct SkyBeacon {
    id: &'static str,
    name: &'static str,
    label: &'static str,
    position: Vec3,
    trip_radius: f32,
    color: Color,
    /// The cubemap entering it installs.
    cubemap: &'static str,
    /// The comms line it answers with.
    line: &'static str,
}

/// The two beacons, one per shipped cubemap. Both are DIRECT asset paths for
/// the same reason the sounds below are: they are built in code and always
/// name base-game art, so a scheme buys them nothing. A ref the BUILDER picks
/// does carry one, and [`AssetIndex::resolved`] resolves it on the way to
/// Play.
const SKY_BEACONS: [SkyBeacon; 2] = [
    SkyBeacon {
        id: "beacon_veil",
        name: "Veil Beacon",
        label: "VEIL",
        position: Vec3::new(-430.0, 140.0, -690.0),
        trip_radius: 130.0,
        color: Color::srgb(0.70, 0.35, 1.0),
        cubemap: "base/textures/cubemap_alt.png",
        line: "Veil relay - you are under the other sky now.",
    },
    SkyBeacon {
        id: "beacon_home",
        name: "Home Beacon",
        label: "HOME",
        position: Vec3::new(40.0, 0.0, 260.0),
        trip_radius: 70.0,
        color: Color::srgb(0.20, 0.90, 1.0),
        cubemap: DEFAULT_SKY,
        line: "Home relay - the old sky is back.",
    },
];

pub(crate) fn setup_scenario(
    mut commands: Commands,
    context: Res<EditContext>,
    nodes: SectionNodes,
    q_objects: ObjectNodes,
    q_ships: Query<(Entity, &NodeId, &ShipNode, &Transform)>,
    q_settings: Query<&ScenarioNode>,
    script: ScriptNodes,
    assets: AssetIndex,
    // Optional: the registry is written by the bundle merge, and a rig that
    // never merged content must still be able to fly the sandbox - it just
    // does not get the retry.
    scenarios: Option<ResMut<GameScenarios>>,
    targeting: Option<Res<TargetingSettings>>,
    catalogs: StationCatalogs,
    stations: Option<ResMut<GameStationDesigns>>,
    ships: Option<ResMut<GameShipDesigns>>,
    project: Option<Res<ModProject>>,
    sections: Option<Res<GameSections>>,
    rocks: Option<Res<RockDesigns>>,
) {
    let targeting = targeting.as_deref().cloned().unwrap_or_default();
    let fleet = lower_fleet(&q_ships, &nodes);
    let mut scenarios = scenarios;
    if let Some(project) = project.as_deref() {
        register_project_content(project, &assets, ships, scenarios.as_deref_mut());
    }
    let scenario = assets.resolved(catalogs.with_stock(|stock| {
        sandbox_scenario(
            &world_settings(&context, &q_settings),
            world_objects(&context, &q_objects, sections.as_deref()),
            &fleet,
            world_script(&context, &script, rocks.as_deref()),
            &targeting,
            stock,
        )
    }));

    // The station designs the range spawns by id, registered for the life of
    // this Play session as the range itself is below. A design the station
    // lint refuses is NOT registered: Play refuses it first
    // (`crate::placement::continue_to_simulation`), and one that got past
    // that reaches the start gate naming an unknown design, which refuses the
    // range with its FAILED TO START report rather than spawning a hull that
    // is not a station.
    let mut registered = Vec::new();
    for (design, faults) in catalogs.designs(&fleet) {
        if faults.is_empty() {
            registered.push(design);
        } else {
            error!(
                "setup_scenario: station design '{}' is refused and not registered: {}",
                design.id,
                faults.join("; ")
            );
        }
    }
    match stations {
        Some(mut stations) => {
            for design in registered {
                stations.retain(|held| held.id != design.id);
                stations.push(design);
            }
        }
        None if !registered.is_empty() => {
            commands.insert_resource(GameStationDesigns(registered));
        }
        None => {}
    }

    // Register the range for the life of this Play session: the DEFEAT
    // overlay's Retry resolves the queued `NextScenario` against this registry,
    // and nothing else publishes this id. The content restart that every exit
    // from gameplay runs rebuilds the registry from files and drops it again,
    // so the Scenarios picker never sees it.
    if let Some(mut scenarios) = scenarios {
        scenarios.insert(scenario.id.clone(), scenario.clone());
    }

    // Use the same admission as ProblemSources::play_blockers.
    commands.trigger(LoadScenario(scenario, HullAdmissionType::EditorPlay));
}

/// What the mod holds that Play registers for its session, as the merge
/// would: its designs and scenarios, refs resolved. Sections, styles and items
/// reach the game through the merge only, once the mod is saved and enabled.
#[derive(Default)]
pub(crate) struct SessionContent {
    /// The mod's ship designs.
    pub(crate) ships: Vec<ShipDesignPrototype>,
    /// The mod's scenarios.
    pub(crate) scenarios: Vec<ScenarioConfig>,
}

impl SessionContent {
    /// Read the session content out of `project`, refs resolved against
    /// `assets`.
    pub(crate) fn of(project: &ModProject, assets: &AssetIndex) -> Self {
        let mut content = Self::default();
        for item in project.data.items() {
            match assets.scoped(|scope| rewrite_refs(item, scope)) {
                AssetDraft::Ship(design) => content.ships.push(design),
                AssetDraft::Scenario(scenario) => content.scenarios.push(scenario),
                _ => {}
            }
        }
        content
    }
}

/// Register the session content for the life of this Play session.
fn register_project_content(
    project: &ModProject,
    assets: &AssetIndex,
    mut ships: Option<ResMut<GameShipDesigns>>,
    mut scenarios: Option<&mut GameScenarios>,
) {
    let content = SessionContent::of(project, assets);
    if let Some(ships) = ships.as_deref_mut() {
        for design in content.ships {
            ships.0.retain(|held| held.id != design.id);
            ships.0.push(design);
        }
    }
    if let Some(scenarios) = scenarios.as_deref_mut() {
        for scenario in content.scenarios {
            scenarios.insert(scenario.id.clone(), scenario);
        }
    }
}

/// The world the sandbox spawns: the DOCUMENT's objects once a document exists,
/// and the stock range before one does.
///
/// Keyed on the document existing, never on it being empty. A builder who
/// deletes every rock gets an empty range, which is the whole point of the
/// world being editable; a rig that reaches Play without ever opening a
/// document still has to be handed something it can fly.
pub(crate) fn world_objects(
    context: &EditContext,
    q_objects: &ObjectNodes,
    sections: Option<&GameSections>,
) -> Vec<ScenarioObjectConfig> {
    match context.scenario() {
        Some(scenario) => lower_objects(scenario, q_objects),
        None => default_world_objects(sections),
    }
}

/// What the sandbox is CALLED and comes up under: the DOCUMENT's settings once
/// a document exists, and the stock ones before one does.
///
/// The same rule [`world_objects`] follows: a range with no document behind it
/// still has to come up under a sky.
pub(crate) fn world_settings(
    context: &EditContext,
    q_settings: &Query<&ScenarioNode>,
) -> ScenarioNode {
    context
        .scenario()
        .and_then(|scenario| q_settings.get(scenario).ok())
        .cloned()
        .unwrap_or_default()
}

/// The script the sandbox runs: the DOCUMENT's handlers once a document
/// exists, and the stock range's own before one does.
///
/// The same rule [`world_objects`] follows, for the same reason: a document
/// whose script the builder emptied runs no script, and a range with no
/// document behind it still has to work.
pub(crate) fn world_script(
    context: &EditContext,
    script: &ScriptNodes,
    rocks: Option<&RockDesigns>,
) -> Vec<ScenarioEventConfig> {
    match context.scenario() {
        Some(scenario) => script.lower(scenario),
        None => default_script(rocks),
    }
}

/// Every object node of the document, flattened back into the config it was
/// lifted from.
///
/// The node's `NodeId` is the scenario object id and the node's `Transform` is
/// the pose - the two facts the editor moves - so this is the whole of the
/// lowering. In id order, because the output is a file.
fn lower_objects(scenario: Entity, q_objects: &ObjectNodes) -> Vec<ScenarioObjectConfig> {
    objects_of(scenario, q_objects)
        .into_iter()
        .map(|(_, id, object, transform)| ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: id.0.clone(),
                name: object.name.clone(),
                position: Meters3::from_engine(transform.translation),
                rotation: transform.rotation,
            },
            kind: object.kind.clone(),
        })
        .collect()
}

/// The stock sandbox world, as authored objects: the planetoid, the hulk
/// corridor, the pickets, the beacons and the light rig.
///
/// What a new document is SEEDED with (see `crate::node::ensure_document`), and
/// what the registry advertises before one exists. These were constants baked
/// into the hand-off; they are the default world now, and everything about them
/// is editable once the editor opens.
///
/// The rock belts are NOT here - they are seeded scatter actions (see
/// [`belt_scatter`]), so the field is the same field on every load and on every
/// retry, and one node per rock would be sixty-four rows in the tree.
pub(crate) fn default_world_objects(sections: Option<&GameSections>) -> Vec<ScenarioObjectConfig> {
    let mut objects = vec![planetoid()];
    if let Some(parts) = sections.and_then(RangeParts::select) {
        objects.extend(
            HULK_POSITIONS
                .iter()
                .enumerate()
                .map(|(index, position)| target_hulk(index, *position, &parts)),
        );
        objects.extend(PICKETS.iter().map(|picket| picket_ship(picket, &parts)));
    } else {
        error!("editor free-flight range requires a unit hull block, controller, thruster, kinetic turret and railgun");
    }
    objects.extend(SKY_BEACONS.iter().map(sky_beacon));
    // The sandbox lights itself: the engine spawns no light, so a scenario that
    // authors none renders black.
    objects.extend(ThreePointRig::around("sandbox", Meters3::ZERO, 10.0).objects());
    objects
}

/// One ship, flattened out of its subtree.
pub(crate) fn lower_ship(
    entity: Entity,
    id: &NodeId,
    ship: &ShipNode,
    pose: Transform,
    nodes: &SectionNodes,
) -> LoweredShip {
    let placed = sections_of(entity, nodes);
    LoweredShip {
        id: id.0.clone(),
        name: ship.name.clone(),
        driver: ship.driver,
        allegiance: ship.allegiance,
        pilot: ship.pilot.clone(),
        sections: placed
            .iter()
            .map(|(_, id, section, transform)| SpaceshipSectionConfig {
                id: id.0.clone(),
                position: transform.translation,
                rotation: transform.rotation,
                source: section.source.clone(),
            })
            .collect(),
        inputs: placed
            .iter()
            .filter(|(_, _, section, _)| !section.binds.is_empty())
            .map(|(_, id, section, _)| (id.0.clone(), section.binds.clone()))
            .collect(),
        style: ship.style.clone(),
        position: pose.translation,
        rotation: pose.rotation,
        station: ship.station,
    }
}

/// EVERY ship of the document, lowered out of it.
///
/// A query WALK, not a resource read: a ship is a subtree, and this is the
/// step that flattens each into the shape the scenario loader consumes.
///
/// A ship's pose is its OWN. The stage is one space and every node stands in
/// it, so a ship flies from the point it was dragged to and turning or moving
/// one moves nothing else. An earlier rule made the player's ship an anchor
/// that pinned the whole fleet to the range origin, which meant dragging the
/// only ship in a document looked like it did nothing at all. A document with
/// no player ship still produces the same empty hull an untouched editor
/// always handed over.
pub(crate) fn lower_fleet(
    q_ships: &Query<(Entity, &NodeId, &ShipNode, &Transform)>,
    nodes: &SectionNodes,
) -> LoweredFleet {
    let mut fleet = LoweredFleet::default();
    let mut ships: Vec<_> = q_ships.iter().collect();
    ships.sort_unstable_by(|a, b| a.1.cmp(b.1));
    for (entity, id, ship, transform) in ships {
        let lowered = lower_ship(entity, id, ship, *transform, nodes);
        match ship.driver {
            ShipDriver::Player => fleet.player = lowered,
            ShipDriver::Ai | ShipDriver::Adrift => fleet.standing.push(lowered),
        }
    }
    fleet
}

/// One lowered ship as the scenario wants it: a flat section list, the input
/// mapping keyed by those sections' STABLE ids, the skin choice and where
/// on the range it spawns.
#[derive(Clone, Default)]
pub(crate) struct LoweredShip {
    /// The SHIP NODE's id, which is also the prototype id a save writes this
    /// design under. Empty only for the placeholder hull a document with no
    /// player ship hands over - there is no node behind that one to name.
    pub(crate) id: String,
    /// What the builder called it, or empty where nothing did. The flown
    /// scenario shows it, which is the whole point of naming a ship.
    pub(crate) name: String,
    /// Who is at the controls, which is what decides the spawn's controller.
    pub(crate) driver: ShipDriver,
    /// Which side it fights for, or `None` to take the driver's default.
    pub(crate) allegiance: Option<Allegiance>,
    /// The AI pilot's standing orders, used only by an AI-driven ship.
    pub(crate) pilot: AIControllerConfig,
    pub(crate) sections: Vec<SpaceshipSectionConfig>,
    pub(crate) inputs: Vec<(SectionId, Vec<InputSource>)>,
    pub(crate) style: Option<String>,
    pub(crate) position: Vec3,
    pub(crate) rotation: Quat,
    /// Whether the range spawns it as a station. See [`crate::station`].
    pub(crate) station: bool,
}

impl LoweredShip {
    /// What the range calls this hull when it spawns as a station: the name
    /// the builder gave it, or one built from its id.
    pub(crate) fn station_name(&self) -> String {
        ship_name(self, &format!("Sandbox Station {}", self.id))
    }
}

/// The whole document, lowered: the player's ship and every hull standing
/// beside it - escorts, seeded pickets, derelict hulks.
#[derive(Default)]
pub(crate) struct LoweredFleet {
    player: LoweredShip,
    standing: Vec<LoweredShip>,
}

impl LoweredFleet {
    /// Every design in the document that a node stands behind, in id order -
    /// what a save writes one ship prototype per.
    ///
    /// The placeholder player hull is skipped: it names no node, so there is
    /// nothing for an instance to reference and nothing to write.
    pub(crate) fn designs(&self) -> impl Iterator<Item = &LoweredShip> {
        std::iter::once(&self.player)
            .chain(self.standing.iter())
            .filter(|ship| !ship.id.is_empty())
    }

    /// Every ship of the document marked as a station, in id order. The
    /// flown ship is never one: the inspector refuses the mark on it.
    pub(crate) fn stations(&self) -> impl Iterator<Item = &LoweredShip> {
        self.standing.iter().filter(|ship| ship.station)
    }
}

/// How a lowered ship names its hull in the config it goes into.
///
/// The same document lowers both ways: Play hands the runtime a hull it can
/// spawn with no catalog behind it, and a SAVE writes a reference to the ship
/// prototype the same file carries - so editing a design changes every
/// instance of it and the file never holds two copies of one hull.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HullForm<'a> {
    /// The whole section list, written out where the ship is spawned.
    Inline,
    /// A reference to the ship prototype `scenario` writes for the node.
    Prototype {
        /// The scenario the design belongs to.
        scenario: &'a str,
    },
}

/// The design a lowered ship spawns, in the form asked for.
///
/// A design with no node behind it falls back to `Inline` whatever was asked:
/// a prototype reference to nothing spawns nothing, and the empty design an
/// untouched editor hands over has to stay an empty design.
fn hull_of(ship: &LoweredShip, form: HullForm) -> ShipDesignSource {
    match form {
        HullForm::Prototype { scenario } if !ship.id.is_empty() => ShipDesignSource::Prototype {
            id: design_id(scenario, &ship.id).as_str().into(),
            section_patches: spawn_patches(ship),
        },
        _ => ShipDesignSource::Inline(ship_design(ship)),
    }
}

/// The section patches a prototype spawn of `ship` carries: a `.nova` hull
/// places its sections as they are, so a tuned section's patch rides on the
/// spawn ([`prototype_design`] writes the hull without it).
fn spawn_patches(ship: &LoweredShip) -> BTreeMap<SectionId, SpaceshipSectionConfigPatch> {
    ship.sections
        .iter()
        .filter_map(|section| match &section.source {
            SectionSource::Prototype { patch, .. } if !patch.is_empty() => Some((
                section.id.clone(),
                SpaceshipSectionConfigPatch {
                    position: None,
                    rotation: None,
                    config: patch.clone(),
                },
            )),
            _ => None,
        })
        .collect()
}

/// The design a prototype spawn of `ship` names. A `.nova` hull names no
/// style and patches no section; the spawn wears the node's style and carries
/// its patches ([`hull_of`]).
pub(crate) fn prototype_design(ship: &LoweredShip) -> ShipDesign {
    let mut design = ship_design(ship);
    for section in &mut design.sections {
        if let SectionSource::Prototype { patch, .. } = &mut section.source {
            *patch = SectionConfigPatch::default();
        }
    }
    design
}

/// The design itself: what is intrinsic to the design, apart from any one
/// spawn.
pub(crate) fn ship_design(ship: &LoweredShip) -> ShipDesign {
    ShipDesign {
        sections: ship.sections.clone(),
        voice: ShipVoice {
            collapse_sound: Some(AssetRef::from(SHIP_COLLAPSE_SOUND)),
            lock_on_sound: Some(AssetRef::from(LOCK_ON_SOUND)),
            lock_off_sound: Some(AssetRef::from(LOCK_OFF_SOUND)),
            radar_deny_sound: Some(AssetRef::from(RADAR_DENY_SOUND)),
            radar_retarget_sound: Some(AssetRef::from(RADAR_RETARGET_SOUND)),
            safety_on_sound: Some(AssetRef::from(SAFETY_ON_SOUND)),
            warn_lock_sound: Some(AssetRef::from(WARN_LOCK_SOUND)),
            ammo_dry_sound: Some(AssetRef::from(AMMO_DRY_SOUND)),
            warn_hull_sound: Some(AssetRef::from(WARN_HULL_SOUND)),
            kill_confirm_sound: Some(AssetRef::from(KILL_CONFIRM_SOUND)),
            torpedo_closing_sound: Some(AssetRef::from(TORPEDO_CLOSING_SOUND)),
            rcs_loop_sound: Some(AssetRef::from(RCS_LOOP_SOUND)),
            ..default()
        },
        ..default()
    }
}

/// Build the range: the world's objects, two rock belts, the wake script, and
/// the ships the editor just built.
///
/// One body for both readers of the document. `id` and `form` are what they
/// disagree about: the Play hand-off builds the sandbox with hulls written out
/// inline, and a SAVE builds a scenario of its own id whose ships reference the
/// prototypes the same file carries.
///
/// `settings` is what the BUILDER said and `range` is what the build target
/// decides, which is why the sky arrives with the first and the id with the
/// second.
pub(crate) fn range_scenario(
    settings: &ScenarioNode,
    range: Range<'_>,
    world: Vec<ScenarioObjectConfig>,
    fleet: &LoweredFleet,
    script: Vec<ScenarioEventConfig>,
    targeting: &TargetingSettings,
    stock: StationStock<'_>,
) -> ScenarioConfig {
    ScenarioConfig {
        description: settings.description.clone(),
        skybox_brightness: settings.skybox_brightness,
        events: range_events(
            range,
            sandbox_objects(world, fleet, range, &script, targeting, stock),
            script,
        ),
        ..ScenarioConfig::new(
            range.id.to_string(),
            settings.name.clone(),
            settings.cubemap.clone(),
            range.file.world.clone(),
        )
    }
}

/// The sky a range comes up under, as a PATH.
///
/// A save cannot write a resolved handle: a handle has no authorable form, so
/// a file written from one refuses to serialize. The path is the same sky the
/// home beacon swaps back to.
pub(crate) const DEFAULT_SKY: &str = "base/textures/cubemap.png";

/// What a new document calls itself until the builder renames it.
pub(crate) const DEFAULT_SCENARIO_NAME: &str = "Saved Range";

/// What a new document says about itself, which is what the stock world is.
pub(crate) const DEFAULT_SCENARIO_DESCRIPTION: &str =
    "A free-flight range: rocks, target hulks, dormant pickets and a planetoid.";

/// Which range a lowering is building: its id, how its ships name their hulls,
/// and whether it may stand in for what the document has not built yet.
///
/// The name, description and sky are NOT here: those the builder authors on
/// the [`ScenarioNode`], and both targets write what they said.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Range<'a> {
    pub(crate) id: &'a str,
    pub(crate) form: HullForm<'a>,
    /// Whether the range may compose a FLIGHT rather than the document.
    ///
    /// Play tolerates an unfinished document: one with no player ship still
    /// gets a hull to sit in, and a ship node with no sections spawns nothing
    /// to fly into. A save must not. A file holding more or less than the
    /// document is not the document, and opening it hands the builder back
    /// something they did not build.
    pub(crate) flight: bool,
    /// What the file being written over says that no node holds.
    pub(crate) file: FileFacts<'a>,
}

/// What a scenario's file says about its range that no node holds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FileFacts<'a> {
    /// The beacons left to the engine's default signature. A file that leaves
    /// one unset chose that, and writing a measured one back would change how
    /// far the beacon locks.
    pub(crate) unsigned: &'a [String],
    /// The world the file runs on. The range is built on it, so the lint
    /// holds each block against the world it would run in.
    pub(crate) world: &'a ScenarioWorldType,
}

impl Default for FileFacts<'_> {
    fn default() -> Self {
        Self {
            unsigned: &[],
            world: &EDITOR_WORLD,
        }
    }
}

/// The world Play's range runs on, and a new scenario's: a void that shows
/// every feature a void may. Play flies a ship the builder made, so its
/// Hull, Inventory and Craft are what the builder tests.
pub(crate) static EDITOR_WORLD: std::sync::LazyLock<ScenarioWorldType> =
    std::sync::LazyLock::new(|| ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD));

impl FileFacts<'_> {
    /// The ids the world brings with no spawn of its own. A handler naming
    /// one names something real.
    fn world_ids(&self) -> impl Iterator<Item = String> {
        let bounded = matches!(
            self.world,
            ScenarioWorldType::Generated(GeneratedWorldConfig {
                bounds: Some(_),
                ..
            })
        );
        bounded.then(|| BOUNDS_AREA_ID.to_string()).into_iter()
    }
}

/// The range Play hands off to: registered so the DEFEAT overlay's Retry can
/// find it by id, skipped by the picker because it is the editor's stage rather
/// than installed content, and carrying its hulls inline because nothing has
/// registered them as prototypes.
///
/// A `Void` ([`EDITOR_WORLD`]), whatever world the open file states: Play
/// has no New Game session, and a session-seeded world cannot arm without
/// one.
pub(crate) fn sandbox() -> Range<'static> {
    Range {
        id: SANDBOX_ID,
        form: HullForm::Inline,
        flight: true,
        file: FileFacts {
            unsigned: &[],
            world: &EDITOR_WORLD,
        },
    }
}

/// The range the Problems tab lints: the one Play flies, on the world the
/// open file states.
///
/// Play's own range is a `Void`, and on a `Void` the lint refuses every block
/// that only a generated world serves. The game loads the file on the file's
/// world, so that is the world its blocks are held against.
pub(crate) fn linted_range(world: &ScenarioWorldType) -> Range<'_> {
    Range {
        file: FileFacts {
            unsigned: &[],
            world,
        },
        ..sandbox()
    }
}

/// Build the sandbox the editor plays: the range above, with the document in it.
///
/// The refs it comes out with are the ones the DOCUMENT holds. A caller flying
/// it has to put them through [`AssetIndex::resolved`] first, because nothing
/// merges this range.
pub(crate) fn sandbox_scenario(
    settings: &ScenarioNode,
    world: Vec<ScenarioObjectConfig>,
    fleet: &LoweredFleet,
    script: Vec<ScenarioEventConfig>,
    targeting: &TargetingSettings,
    stock: StationStock<'_>,
) -> ScenarioConfig {
    range_scenario(settings, sandbox(), world, fleet, script, targeting, stock)
}

/// Everything the range spawns on start: the world's own objects, then the
/// builder's whole fleet.
///
/// The fleet is NOT in the world list because it is not one: a ship node is
/// designed section by section and lowers through [`lower_fleet`], while an
/// object node is placed and lowers verbatim. Both end up in the same OnStart
/// handler, which is what makes them one saved scenario.
///
/// `flight` is what a save and a Play disagree about. A save spawns the
/// document and nothing else, so that opening the file gives the same nodes
/// back. Play adds what it needs to be flyable at all.
fn sandbox_objects(
    mut objects: Vec<ScenarioObjectConfig>,
    fleet: &LoweredFleet,
    range: Range,
    script: &[ScenarioEventConfig],
    targeting: &TargetingSettings,
    stock: StationStock<'_>,
) -> Vec<ScenarioObjectConfig> {
    let Range { form, flight, .. } = range;
    // A file's player spawn may stand as authored, with no ship node behind it.
    let flown = objects
        .iter()
        .find(|object| is_player_spawn(object))
        .map(|object| object.base.position.to_engine());
    let spawn = flown.unwrap_or(fleet.player.position);
    sign_beacons(&mut objects, spawn, range.file.unsigned, targeting);
    // A document with no player ship still has to be flyable, so Play hands
    // the runtime a bare hull to sit in. Saving one would write a ship node
    // the builder never added. A script that spawns the start role or a
    // player-flown ship brings the player ship itself, and a hull beside it
    // would be a second one: the runtime allows one player ship.
    let unflown = flown.is_none() && !script_spawns_the_player(script);
    if (flight && unflown) || !fleet.player.id.is_empty() {
        objects.push(player_ship(&fleet.player, form));
    }
    // A blank Add Ship is a decision not yet made rather than a zero-section
    // spaceship, so Play skips it. A save keeps it: the node is the builder's,
    // and dropping it loses their place.
    objects.extend(
        fleet
            .standing
            .iter()
            .filter(|ship| !flight || !ship.sections.is_empty())
            .map(|ship| standing_spawn(ship, form, stock)),
    );

    objects
}

/// Whether any handler of `script` spawns the start role or a player-flown
/// ship, however deeply nested.
fn script_spawns_the_player(script: &[ScenarioEventConfig]) -> bool {
    let mut found = false;
    for action in script.iter().flat_map(|event| &event.actions) {
        action.walk(&mut |action| {
            found |= match action {
                EventActionConfig::SpawnStartRole(_) => true,
                EventActionConfig::SpawnScenarioObject(object) => is_player_spawn(object),
                _ => false,
            };
        });
    }
    found
}

/// Whether this object spawns the ship the player flies.
fn is_player_spawn(object: &ScenarioObjectConfig) -> bool {
    matches!(
        &object.kind,
        ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller: SpaceshipController::Player(_),
            ..
        })
    )
}

/// The spawn a lowered ship writes. `stock` cuts a station spawn's goods.
pub(crate) fn spawn_of(
    ship: &LoweredShip,
    form: HullForm,
    stock: StationStock<'_>,
) -> ScenarioObjectConfig {
    if ship.driver == ShipDriver::Player {
        player_ship(ship, form)
    } else {
        standing_spawn(ship, form, stock)
    }
}

/// The spawn of a ship nobody flies.
fn standing_spawn(
    ship: &LoweredShip,
    form: HullForm,
    stock: StationStock<'_>,
) -> ScenarioObjectConfig {
    if ship.station {
        standing_station(ship, form, stock)
    } else {
        standing_ship(ship, form)
    }
}

/// The planetoid: a barren world with an explicit mass, so it reads as a
/// proper well and as scenery rather than a target.
fn planetoid() -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: "planetoid".to_string(),
            name: "Planetoid".to_string(),
            position: Meters3::from_engine(PLANETOID_POSITION),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Planet(PlanetConfig::new(
            PlanetType::BarrenRock,
            PLANETOID_RADIUS,
            PLANETOID_SEED,
            PLANETOID_MASS,
        )),
    }
}

/// One inert target: a ship-shaped cross of bare hull, no controller, no
/// pilot, no allegiance. It has never carried a weapon section, so the
/// integrity layer never NEUTRALIZES it either - it is a silhouette that takes
/// damage and comes apart, and nothing else.
struct RangeParts<'a> {
    heavy: &'a str,
    light: &'a str,
    bridge: &'a str,
    drive: &'a str,
    turret: &'a str,
    railgun: &'a str,
}

impl<'a> RangeParts<'a> {
    fn select(sections: &'a GameSections) -> Option<Self> {
        let hull = |strongest| {
            sections
                .unit_hull_blocks()
                .min_by(|a, b| {
                    if strongest {
                        (b.base.health / b.base.density)
                            .total_cmp(&(a.base.health / a.base.density))
                            .then_with(|| a.base.density.total_cmp(&b.base.density))
                    } else {
                        a.base.health.total_cmp(&b.base.health)
                    }
                })
                .map(|section| section.base.id.as_str())
        };
        let lightest = |class| {
            sections
                .by_class(class)
                .min_by(|a, b| {
                    a.base
                        .collider
                        .unwrap_or_default()
                        .volume()
                        .total_cmp(&b.base.collider.unwrap_or_default().volume())
                        .then_with(|| a.base.health.total_cmp(&b.base.health))
                })
                .map(|section| section.base.id.as_str())
        };
        Some(Self {
            heavy: hull(true)?,
            light: hull(false)?,
            bridge: lightest(SectionClass::Controller)?,
            drive: lightest(SectionClass::Thruster)?,
            turret: &sections.by_class(SectionClass::Turret).find(|section| {
                matches!(&section.kind, SectionKind::Turret(config) if config.bullet_kind == DamageType::Kinetic)
            })?.base.id,
            railgun: lightest(SectionClass::Railgun)?,
        })
    }
}

fn target_hulk(index: usize, position: Vec3, parts: &RangeParts) -> ScenarioObjectConfig {
    let hull = |id: &str, offset: Vec3, prototype: &str| SpaceshipSectionConfig {
        id: id.to_string(),
        position: offset,
        rotation: Quat::IDENTITY,
        source: SectionSource::prototype(prototype),
    };

    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: format!("hulk_{index}"),
            name: format!("Derelict Hulk {index}"),
            position: Meters3::from_engine(position),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller: SpaceshipController::None,
            design: ShipDesignSource::Inline(ShipDesign {
                sections: vec![
                    hull("spine", Vec3::ZERO, parts.heavy),
                    hull("bow", Vec3::new(0.0, 0.0, -1.0), parts.light),
                    hull("stern", Vec3::new(0.0, 0.0, 1.0), parts.light),
                    hull("port", Vec3::new(-1.0, 0.0, 0.0), parts.light),
                    hull("starboard", Vec3::new(1.0, 0.0, 0.0), parts.light),
                ],
                ..default()
            }),
            inventory: ShipInventoryStock::new([]),
            ..default()
        }),
    }
}

/// One dormant picket: a real armed corvette under AI, spawned NEUTRAL.
///
/// `spinal` pickets carry the railgun lance on top of the shared PDC. That is
/// the sandbox's whole railgun beat: the only shipped craft that fires one,
/// parked at the far end of the range so a builder meets the charge cue before
/// they meet the slug.
///
/// Neutral is the dormancy. The AI runs its passive routine (here: station
/// keeping, no patrol) and never acquires, because acquisition only looks at
/// hostile contacts. `wake_picket` flips the allegiance and the same pilot
/// starts fighting - no controller swap, no second spawn.
fn picket_ship(picket: &Picket, parts: &RangeParts) -> ScenarioObjectConfig {
    let section =
        |id: &str, offset: Vec3, rotation: Quat, prototype: &str| SpaceshipSectionConfig {
            id: id.to_string(),
            position: offset,
            rotation,
            source: SectionSource::prototype(prototype),
        };

    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: picket.id.to_string(),
            name: picket.name.to_string(),
            position: Meters3::from_engine(picket.position),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            allegiance: Some(Allegiance::Neutral),
            controller: SpaceshipController::AI(AIControllerConfig {
                // Territorial: a woken picket fights over its own patch and
                // gives up if the player runs. Otherwise waking one drags a
                // pursuer across the whole range.
                leash: Some(Meters(4000.0)),
                // It wakes hot - the wake IS the warning, and the trip sphere
                // gives the player a beat before the guns bear.
                ..default()
            }),
            design: ShipDesignSource::Inline(ShipDesign {
                sections: vec![
                    section("controller", Vec3::ZERO, Quat::IDENTITY, parts.bridge),
                    section(
                        "hull_front",
                        Vec3::new(0.0, 0.0, 1.0),
                        Quat::IDENTITY,
                        parts.heavy,
                    ),
                    section(
                        "hull_back",
                        Vec3::new(0.0, 0.0, -1.0),
                        Quat::IDENTITY,
                        parts.heavy,
                    ),
                    section(
                        "thruster",
                        Vec3::new(0.0, 0.0, 2.0),
                        Quat::IDENTITY,
                        parts.drive,
                    ),
                    if picket.spinal {
                        // The bore owns the nose face, so the PDC moves to the
                        // roof of the same plate rather than standing in front
                        // of the muzzle.
                        section(
                            "turret",
                            Vec3::new(0.0, 0.75, -1.0),
                            Quat::IDENTITY,
                            parts.turret,
                        )
                    } else {
                        // Seated on the rear hull's -Z face: the shared PDC
                        // bolts down by its base plate a quarter-cell in.
                        section(
                            "turret",
                            Vec3::new(0.0, 0.0, -1.75),
                            Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                            parts.turret,
                        )
                    },
                ]
                .into_iter()
                .chain(picket.spinal.then(|| {
                    // Three cells long, breech on the nose plate's -Z face, so
                    // the muzzle stands clear at the front of the hull. The
                    // picket keeps every plate it had - the lance is bolted
                    // ON, which is what makes it the heavier ship.
                    section(
                        "lance",
                        Vec3::new(0.0, 0.0, -3.0),
                        Quat::IDENTITY,
                        parts.railgun,
                    )
                }))
                .collect(),
                ..default()
            }),
            inventory: ShipInventoryStock::new([]),
            ..default()
        }),
    }
}

/// Give every beacon that authored no signature of its own the one the player
/// spawn needs to designate the FURTHEST beacon on the range.
///
/// DERIVED, because both halves move. The builder drags a beacon where they
/// like, and `signature_range_per_unit` is a live setting a mod may retune. The
/// hand-derived 300 m this replaced bought 9 km against the deepest beacon the
/// stock range happened to ship with, so dragging the Veil beacon out dropped
/// it off the lock list with nothing on screen to say why.
///
/// One signature for all of them rather than one each: a beacon nearer than the
/// furthest is already inside the range this buys, and a range where two nav
/// marks lock at different distances reads as a bug rather than as a design.
///
/// A beacon that DID author a signature keeps it. `None` is the field's
/// documented "give me the default", and this is the sandbox's answer to it.
fn sign_beacons(
    objects: &mut [ScenarioObjectConfig],
    spawn: Vec3,
    unsigned: &[String],
    targeting: &TargetingSettings,
) {
    // A ratio of zero is a radar that cannot see a signed body at all. Nothing
    // this could write would help, and the division would not be a number.
    if targeting.signature_range_per_unit <= 0.0 {
        return;
    }
    let reach = objects
        .iter()
        .filter(|object| matches!(object.kind, ScenarioObjectKind::Beacon(_)))
        .map(|object| object.base.position.to_engine().distance(spawn))
        .fold(0.0, f32::max);
    let signature = Meters::from_engine(reach / targeting.signature_range_per_unit);
    for object in objects {
        if let ScenarioObjectKind::Beacon(beacon) = &mut object.kind {
            if !unsigned.contains(&object.base.id) {
                beacon.lock_signature.get_or_insert(signature);
            }
        }
    }
}

/// One sky beacon: a lockable nav orb that is its own trigger sphere.
fn sky_beacon(beacon: &SkyBeacon) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: beacon.id.to_string(),
            name: beacon.name.to_string(),
            position: Meters3::from_engine(beacon.position),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Beacon(BeaconConfig {
            label: beacon.label.to_string(),
            radius: Meters(30.0),
            color: beacon.color,
            area_radius: Some(Meters::from_engine(beacon.trip_radius)),
            // Left to [`sign_beacons`], which measures the range the builder
            // actually laid out.
            lock_signature: None,
        }),
    }
}

/// What the range calls a lowered ship: the name the builder gave it, or the
/// one the sandbox used before ships could be named.
fn ship_name(ship: &LoweredShip, fallback: &str) -> String {
    if ship.name.is_empty() {
        fallback.to_string()
    } else {
        ship.name.clone()
    }
}

/// The ship the editor just built, with the keybinds it was built with.
fn player_ship(player: &LoweredShip, form: HullForm) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: PLAYER_ID.to_string(),
            name: ship_name(player, "Player's Spaceship"),
            position: Meters3::from_engine(player.position),
            rotation: player.rotation,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            allegiance: player.allegiance,
            controller: SpaceshipController::Player(PlayerControllerConfig {
                input_mapping: player.inputs.iter().cloned().collect(),
                // The editor sandbox keeps normal finite magazines. Safe even
                // on a range built for shooting: weapons auto-reload, so a dry
                // gun is a cadence beat rather than a permanent disarm.
            }),
            design: hull_of(player, form),
            look: ShipLook {
                style: player.style.clone(),
                ..default()
            },
            inventory: ShipInventoryStock::new([]),
            ..default()
        }),
    }
}

/// One ship of the document that the player does not fly, standing where it
/// was dragged to.
///
/// Every fact about it comes off its own node: an escort the builder added is
/// a NEUTRAL AI ship by default, a picket is the same with the leash it was
/// seeded with, and a target hulk has nobody at the controls at all. It flies
/// (or sits) with exactly the sections it was built from - what you laid out
/// on the stage is what the range holds.
fn standing_ship(ship: &LoweredShip, form: HullForm) -> ScenarioObjectConfig {
    let controller = match ship.driver {
        // A ship the document lowers here is not the flown one, whatever its
        // node says: `lower_fleet` routes the player's elsewhere.
        ShipDriver::Player | ShipDriver::Ai => SpaceshipController::AI(ship.pilot.clone()),
        ShipDriver::Adrift => SpaceshipController::None,
    };
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: ship.id.clone(),
            name: ship_name(ship, &format!("Sandbox Ship {}", ship.id)),
            position: Meters3::from_engine(ship.position),
            rotation: ship.rotation,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            allegiance: ship.allegiance,
            controller,
            design: hull_of(ship, form),
            look: ShipLook {
                style: ship.style.clone(),
                ..default()
            },
            inventory: ShipInventoryStock::new([]),
            ..default()
        }),
    }
}

/// One ship of the document marked as a station, parked where it was
/// dragged to and spawned by its station design's id.
///
/// The side is the node's own, or Neutral where it states none - the side an
/// AI ship the builder adds stands on. No driver makes it a dead station; the
/// station spawn picks its own AI for a living one. It starts at rest, at
/// the sandbox advancement and credits, with the goods `stock` cuts to its hold.
fn standing_station(
    ship: &LoweredShip,
    form: HullForm,
    stock: StationStock<'_>,
) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: ship.id.clone(),
            name: ship.station_name(),
            position: Meters3::from_engine(ship.position),
            rotation: ship.rotation,
        },
        kind: ScenarioObjectKind::Station(StationConfig {
            look: ShipLook {
                style: ship.style.clone(),
                ..default()
            },
            market: None,
            design: match form {
                // A save writes the design whole, as a generated station
                // spawns: a `.nova` station blueprint holds only the root
                // research, and a sandbox station builds every part.
                HullForm::Prototype { .. } => StationDesignSource::Inline(
                    station::station_design(ship, stock.research).design,
                ),
                // Play spawns the design it registers for the session.
                HullForm::Inline => StationDesignSource::Prototype(station_design_id(ship)),
            },
            advancement: station::ADVANCEMENT,
            inventory: stock.of(ship),
            credits: station::CREDITS,
            allegiance: ship.allegiance.unwrap_or(Allegiance::Neutral),
            derelict: ship.driver == ShipDriver::Adrift,
            initial_velocity: MetersPerSecond3::ZERO,
        }),
    }
}

/// One belt as a seeded scatter action.
fn belt_scatter(belt: &Belt, rocks: &RockDesigns) -> EventActionConfig {
    let design = |kind: &str| {
        rocks
            .design(kind)
            .expect("RockDesigns names every natural kind")
            .clone()
    };
    EventActionConfig::ScatterObjects(ScatterObjectsConfig {
        id_prefix: belt.id_prefix.to_string(),
        count: belt.count,
        seed: belt.seed,
        region: ScatterRegion::Box {
            min: Meters3::from_engine(belt.min),
            max: Meters3::from_engine(belt.max),
        },
        template: ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: belt.id_prefix.to_string(),
                name: belt.name.to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: design(KIND_ROCK),
                // DIRECT paths, not dep://: the editor's world is built at
                // runtime outside the mod merge, so scheme refs would never
                // rewrite.
                kind: KIND_ROCK.into(),
                destroy_sound: Some(AssetRef::from(DESTROY_SOUND)),
                radius: Meters::from_engine(belt.radius.0),
                initial_velocity: MetersPerSecond3::ZERO,
                texture: AssetRef::from(ASTEROID_TEXTURE),
                seed: None,
                lock_signature: None,
            }),
        },
        asteroid_radius: Some((
            Meters::from_engine(belt.radius.0),
            Meters::from_engine(belt.radius.1),
        )),
        // Mixed, because the sandbox is where a creator meets the editor and
        // a range of one grey rock teaches that a rock is one grey thing.
        // Stone-heavy all the same: this is a shooting range, and the kinds
        // are here to be noticed, not to be the subject.
        asteroid_designs: vec![
            (design(KIND_ROCK), KIND_ROCK.into(), 10),
            (design(KIND_CARBON), KIND_CARBON.into(), 3),
            (design(KIND_ICE), KIND_ICE.into(), 2),
            (design(KIND_METAL), KIND_METAL.into(), 1),
        ],
        min_separation: Some(Meters::from_engine(belt.separation)),
    })
}

/// A boolean expression node, for the once-only wake guards.
fn boolean(value: bool) -> VariableExpressionNode {
    VariableExpressionNode::new_term(VariableTermNode::new_factor(
        VariableFactorNode::new_literal(VariableLiteral::Boolean(value)),
    ))
}

/// A named-variable expression node.
fn variable(name: &str) -> VariableExpressionNode {
    VariableExpressionNode::new_term(VariableTermNode::new_factor(VariableFactorNode::new_name(
        name.to_string(),
    )))
}

/// The scenario variable that remembers a picket has already woken, so the
/// comms line fires once rather than on every re-entry of its trip sphere.
fn woke_key(picket: &Picket) -> String {
    format!("{}_awake", picket.id)
}

/// The two ways a picket wakes: the player PAINTS it (combat lock), or the
/// player CROWDS it (flies into its trip sphere). Same actions either way.
fn wake_picket(picket: &Picket) -> Vec<ScenarioEventConfig> {
    let key = woke_key(picket);
    let still_asleep = EventFilterConfig::Expression(ExpressionFilterConfig(
        VariableConditionNode::new_equals(variable(&key), boolean(false)),
    ));
    let wake = vec![
        EventActionConfig::VariableSet(VariableSetActionConfig {
            key: key.clone(),
            expression: boolean(true),
        }),
        EventActionConfig::SetAllegiance(SetAllegianceActionConfig {
            id: picket.id.to_string(),
            allegiance: Allegiance::Enemy,
        }),
        EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
            accent: default_comms_accent(),
            speaker: picket.callsign.to_string(),
            text: "Contact acknowledged. Weapons free.".to_string(),
            dwell: None,
            icon: None,
        }),
    ];

    vec![
        // Painted: the lock event's primary entity is the TARGET, the other is
        // the ship that locked it.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnCombatLockStart,
            once: None,
            filters: vec![
                EventFilterConfig::Entity(EntityFilterConfig {
                    id: Some(picket.id.to_string()),
                    other_id: Some(PLAYER_ID.to_string()),
                    ..default()
                }),
                still_asleep.clone(),
            ],
            actions: wake.clone(),
        },
        // Crowded: the trip sphere's own id is the primary entity.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnEnter,
            once: None,
            filters: vec![
                EventFilterConfig::Entity(EntityFilterConfig {
                    id: Some(trip_area_id(picket)),
                    other_id: Some(PLAYER_ID.to_string()),
                    ..default()
                }),
                still_asleep,
            ],
            actions: wake,
        },
    ]
}

/// The scenario area id of a picket's proximity trip.
fn trip_area_id(picket: &Picket) -> String {
    format!("{}_trip", picket.id)
}

/// The proximity trip sphere around one picket.
fn trip_area(picket: &Picket) -> EventActionConfig {
    EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
        id: trip_area_id(picket),
        name: format!("{} Trip", picket.name),
        position: Meters3::from_engine(picket.position),
        rotation: Quat::IDENTITY,
        radius: Meters::from_engine(picket.trip_radius),
    })
}

/// Flying through a beacon swaps the sky and says so. Deliberately UNGUARDED,
/// unlike the picket wakes: re-entering a beacon is meant to swap the sky
/// again, which is the whole point of having two.
fn beacon_swaps_the_sky(beacon: &SkyBeacon) -> ScenarioEventConfig {
    ScenarioEventConfig {
        label: None,
        position: None,
        name: EventConfig::OnEnter,
        once: None,
        filters: vec![EventFilterConfig::Entity(EntityFilterConfig {
            id: Some(beacon.id.to_string()),
            other_id: Some(PLAYER_ID.to_string()),
            ..default()
        })],
        actions: vec![
            EventActionConfig::SetSkybox(SetSkyboxActionConfig::new(beacon.cubemap)),
            EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
                accent: default_comms_accent(),
                speaker: beacon.label.to_string(),
                text: beacon.line.to_string(),
                dwell: None,
                icon: None,
            }),
        ],
    }
}

/// The range's whole script: the derived spawn handler, then the document's
/// own handlers.
///
/// The SPAWN handler is derived and stays derived. It is the layout written as
/// an action list, and an authored copy of it would be a second answer to
/// "what stands on this range" - one the tree could disagree with the moment a
/// rock was dragged. Everything else - the belts, the trip spheres, the
/// wake-ups, the briefing, the outcome - is the document's, held as event
/// nodes and lowered through [`world_script`].
fn range_events(
    range: Range,
    objects: Vec<ScenarioObjectConfig>,
    script: Vec<ScenarioEventConfig>,
) -> Vec<ScenarioEventConfig> {
    let spawned: HashSet<String> = objects
        .iter()
        .map(|object| object.base.id.clone())
        .chain(range.file.world_ids())
        .collect();
    let mut events = vec![ScenarioEventConfig {
        label: None,
        position: None,
        name: EventConfig::OnStart,
        once: None,
        filters: vec![],
        // The world's own lights come through `objects` - the engine spawns
        // none, so a scenario that authors none renders black. (The editor
        // VIEW has its own light - `ui/mod.rs` - which is a different
        // surface.)
        actions: objects
            .into_iter()
            .map(EventActionConfig::SpawnScenarioObject)
            .collect(),
    }];
    events.extend(following_the_objects(script, spawned, range.id));
    events
}

/// The script, minus the handlers that name something the range never spawns.
///
/// A handler naming an id nothing spawns is a lint ERROR and the loader
/// refuses the scenario over it, so a document that lost its pickets, its
/// beacons or its player ship has to lose their handlers too. Deleting the
/// object is the gesture; the panel paints the reference as a fault before the
/// drop, so the handler does not vanish unannounced.
///
/// Declarations are collected from the WHOLE script before anything is
/// dropped, so a handler is never judged against a spawn a later one makes.
fn following_the_objects(
    script: Vec<ScenarioEventConfig>,
    mut spawned: HashSet<String>,
    range: &str,
) -> Vec<ScenarioEventConfig> {
    let named: Vec<NamedIds> = script.iter().map(named_ids).collect();
    for ids in &named {
        spawned.extend(ids.declared.iter().cloned());
    }
    let prefixes: Vec<String> = named
        .iter()
        .flat_map(|ids| ids.prefixes.iter().cloned())
        .collect();
    script
        .into_iter()
        .zip(named)
        .filter(|(_, ids)| {
            ids.referenced
                .iter()
                .all(|id| object_reference_resolves(id, &spawned, &prefixes))
        })
        .map(|(mut event, _)| {
            retarget_retries(&mut event.actions, SANDBOX_ID, range);
            event
        })
        .collect()
}

/// Rewrite a retry that names `from` so it names `to` instead.
///
/// A `NextScenario` naming the document's own range is the document's name for
/// ITSELF - the seeded death handler offers this range again - and which id
/// that range answers to is decided by the lowering: `editor_sandbox` on Play,
/// `editor_save` in a file. Left alone, a saved range's retry would reload a
/// scenario the saved mod does not contain.
///
/// In memory the document always names itself [`SANDBOX_ID`], so this runs
/// BOTH ways: the lowering points a retry at the range being written, and
/// [`crate::bundle::lift_content`] points it back at the sandbox when a saved
/// range is opened. Without the return leg a document that had been through a
/// file would keep the FILE's id, Play would lower it into `editor_sandbox`
/// beside a retry naming `editor_save`, and the range would refuse to start on
/// a dangling reference.
/// Nesting is [`EventActionConfig::walk_mut`]'s to know, not this function's.
/// A hand-rolled match here would have to be revisited for every arm that ever
/// nests - and a retry inside a Cinematic scene, missed that way, keeps the
/// wrong id through a save and the range refuses to start on it.
pub(crate) fn retarget_retries(actions: &mut [EventActionConfig], from: &str, to: &str) {
    for action in actions {
        action.walk_mut(&mut |action| {
            if let EventActionConfig::NextScenario(next) = action {
                if next.scenario_id == from {
                    next.scenario_id = to.to_string();
                }
            }
        });
    }
}

/// The script a new document opens with: everything the range does that is not
/// putting its objects on the board.
///
/// These were constants written into the hand-off until the editor could hold
/// them. They are seeded into the document instead, as event nodes, so the
/// first thing a builder sees in the EVENTS tab is a working scenario they can
/// read - a briefing, an objective, two ways to wake a picket, a sky that
/// swaps, and a death that offers a retry.
///
/// The belts are rock the base manifest's `rock_designs` name, so with none the
/// range stands up without them.
pub(crate) fn default_script(rocks: Option<&RockDesigns>) -> Vec<ScenarioEventConfig> {
    let mut events = vec![
        // The range stands ITSELF up: the two rock belts, the proximity trips
        // the wake-ups fire on, and the guard variable each wake reads. The
        // variables have to exist before the first filter reads one.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: rocks
                .into_iter()
                .flat_map(|rocks| BELTS.iter().map(move |belt| belt_scatter(belt, rocks)))
                .chain(PICKETS.iter().map(trip_area))
                .chain(PICKETS.iter().map(|picket| {
                    EventActionConfig::VariableSet(VariableSetActionConfig {
                        key: woke_key(picket),
                        expression: boolean(false),
                    })
                }))
                .collect(),
        },
        // The standing objective. Nothing completes it - there is nothing to
        // complete - so it stays on the HUD as the sandbox's only instruction.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: vec![
                EventActionConfig::Objective(ObjectiveActionConfig::new(
                    "sandbox_free_flight",
                    "Free flight: press F1 to return to the editor",
                )),
                EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
                    accent: default_comms_accent(),
                    speaker: "Range Control".to_string(),
                    text: "Range is yours. Hulks to port, live pickets deeper in - they wake if \
                           you paint them or crowd them. F1 puts you back on the build deck."
                        .to_string(),
                    dwell: None,
                    icon: None,
                }),
            ],
        },
        // Death is the only outcome, and it offers this same range again.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnDestroyed,
            once: None,
            filters: player(PLAYER_ID),
            actions: [EventActionConfig::DebugMessage(DebugMessageActionConfig {
                message: "The player's spaceship was destroyed!".to_string(),
            })]
            .into_iter()
            .chain(retry(
                "Range is quiet. Your ship is part of the scenery now.",
            ))
            .collect(),
        },
        // Shot to pieces without dying: the same offer. A ship that never
        // carried a weapon cannot reach this, so an unarmed build is not
        // instantly "neutralized" off the line.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnNeutralized,
            once: None,
            filters: player(PLAYER_ID),
            actions: retry("Nothing left to fight with - you drift the range dead."),
        },
    ];
    events.extend(PICKETS.iter().flat_map(wake_picket));
    events.extend(SKY_BEACONS.iter().map(beacon_swaps_the_sky));
    events
}

/// The outcome a death declares, and the retry it queues.
///
/// `linger` holds the switch until the overlay's Retry (or Enter) releases it.
/// The scenario named is [`SANDBOX_ID`], which [`retarget_retries`] rewrites
/// to whichever range the document was lowered into.
fn retry(message: &str) -> Vec<EventActionConfig> {
    vec![
        EventActionConfig::Outcome(OutcomeActionConfig::new(
            ScenarioOutcomeKind::Defeat,
            message,
        )),
        EventActionConfig::NextScenario(NextScenarioActionConfig {
            scenario_id: SANDBOX_ID.to_string(),
            linger: true,
            delay: None,
        }),
    ]
}

/// The filter that scopes a handler to one ship by id.
fn player(id: &str) -> Vec<EventFilterConfig> {
    vec![EventFilterConfig::Entity(EntityFilterConfig {
        id: Some(id.to_string()),
        type_name: None,
        ..default()
    })]
}

#[cfg(test)]
pub(crate) fn range_test_catalog() -> GameSections {
    GameSections(nova_authoring::generation::build_section_catalog())
}

#[cfg(test)]
mod tests {
    /// The point the range is laid out around. Ships no longer spawn here by
    /// rule - each stands where the builder put it - but the belts, planetoid
    /// and pickets are still authored about this point, and the layout tests
    /// measure from it.
    const RANGE_ORIGIN: Vec3 = Vec3::ZERO;

    use bevy::ecs::system::RunSystemOnce;
    use nova_gameplay::prelude::{GameItems, GameResearchTree, GravitySettings, GravityWell};

    use super::*;
    use crate::{
        config::SelectedNode,
        node::{ensure_document, ObjectNode},
    };

    /// The camera's far plane (bevy's `PerspectiveProjection` default, which
    /// nothing in the game overrides). A body authored past this is simply not
    /// drawn until the player closes on it, so the whole range stays inside it.
    const CAMERA_FAR: f32 = 1000.0;

    static NO_SECTIONS: std::sync::LazyLock<GameSections> =
        std::sync::LazyLock::new(GameSections::default);
    static NO_ITEMS: std::sync::LazyLock<GameItems> = std::sync::LazyLock::new(GameItems::default);
    static NO_RESEARCH: std::sync::LazyLock<GameResearchTree> =
        std::sync::LazyLock::new(GameResearchTree::default);

    /// Station spawn stock against no catalogs: these ranges place no
    /// station, so the cut is never asked.
    fn no_stock() -> StationStock<'static> {
        StationStock {
            sections: &NO_SECTIONS,
            items: &NO_ITEMS,
            research: &NO_RESEARCH,
        }
    }

    /// A file's player spawn may stand as authored, with no ship node. Play
    /// flies it: a placeholder beside it would be a second `player`.
    #[test]
    fn play_flies_a_kept_player_spawn_and_adds_no_placeholder() {
        let flown = LoweredShip {
            id: "ship_1".to_string(),
            ..default()
        };
        let kept = player_ship(&flown, sandbox().form);

        let objects = sandbox_objects(
            vec![kept],
            &LoweredFleet::default(),
            sandbox(),
            &[],
            &TargetingSettings::default(),
            no_stock(),
        );

        assert_eq!(objects.iter().filter(|o| is_player_spawn(o)).count(), 1);
    }

    /// A script whose start handler spawns the player ship beside other
    /// actions, as the tutorial does, flies that ship. A placeholder beside it
    /// would be a second player ship, which the runtime refuses.
    #[test]
    fn play_adds_no_placeholder_beside_a_scripted_player_spawn() {
        let flown = LoweredShip {
            id: "trainer".to_string(),
            ..default()
        };
        let script = [ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: Some("start".into()),
            filters: Vec::new(),
            actions: vec![EventActionConfig::SpawnScenarioObject(player_ship(
                &flown,
                sandbox().form,
            ))],
        }];

        let objects = sandbox_objects(
            Vec::new(),
            &LoweredFleet::default(),
            sandbox(),
            &script,
            &TargetingSettings::default(),
            no_stock(),
        );

        assert_eq!(objects.iter().filter(|o| is_player_spawn(o)).count(), 0);
    }

    /// A file that leaves a beacon's signature unset chose the engine's value.
    #[test]
    fn a_save_keeps_a_beacon_the_file_left_unsigned() {
        let unsigned = vec!["beacon_veil".to_string()];
        let mut objects = default_world_objects(Some(&range_test_catalog()));
        let targeting = TargetingSettings::default();

        sign_beacons(&mut objects, RANGE_ORIGIN, &unsigned, &targeting);

        let signature = |id: &str| match &find(&objects, id).kind {
            ScenarioObjectKind::Beacon(beacon) => beacon.lock_signature,
            _ => panic!("{id} is a beacon"),
        };
        assert_eq!(signature("beacon_veil"), None);
        assert!(signature("beacon_home").is_some());
    }

    fn objects() -> Vec<ScenarioObjectConfig> {
        sandbox_objects(
            default_world_objects(Some(&range_test_catalog())),
            &LoweredFleet::default(),
            sandbox(),
            &[],
            &TargetingSettings::default(),
            no_stock(),
        )
    }

    fn events() -> Vec<ScenarioEventConfig> {
        range_events(
            sandbox(),
            objects(),
            default_script(Some(&crate::node::test_rocks())),
        )
    }

    /// Every id the SCRIPT names: the entities its filters match on, and the
    /// ships its actions reach for. Not the spawns - those are where ids come
    /// from rather than uses of one.
    fn referenced_ids(events: &[ScenarioEventConfig]) -> HashSet<String> {
        let mut ids = HashSet::new();
        for event in events {
            for filter in &event.filters {
                if let EventFilterConfig::Entity(entity) = filter {
                    ids.extend(entity.id.clone());
                    ids.extend(entity.other_id.clone());
                }
            }
            for action in &event.actions {
                if let EventActionConfig::SetAllegiance(set) = action {
                    ids.insert(set.id.clone());
                }
            }
        }
        ids
    }

    /// Every id the range PUTS on the board: the objects it spawns and the
    /// areas it creates.
    fn defined_ids(events: &[ScenarioEventConfig]) -> HashSet<String> {
        events
            .iter()
            .flat_map(|event| &event.actions)
            .filter_map(|action| match action {
                EventActionConfig::SpawnScenarioObject(object) => Some(object.base.id.clone()),
                EventActionConfig::CreateScenarioArea(area) => Some(area.id.clone()),
                _ => None,
            })
            .collect()
    }

    /// A hull built here flies with the cockpit's own voice.
    ///
    /// A design that omits a cue is SILENT for it rather than borrowing
    /// another ship's, so a lowered ship carrying only its collapse sound
    /// flies a mute radar and a mute RCS. Generate makes that the common
    /// case: a collapsed hull is sections and cladding, and `nova_wfc` names
    /// no asset.
    #[test]
    fn a_lowered_ship_carries_the_cockpit_feedback_voice() {
        let voice = ship_design(&LoweredShip::default()).voice;

        assert_eq!(voice.lock_on_sound, Some(AssetRef::from(LOCK_ON_SOUND)));
        assert_eq!(voice.lock_off_sound, Some(AssetRef::from(LOCK_OFF_SOUND)));
        assert_eq!(
            voice.radar_deny_sound,
            Some(AssetRef::from(RADAR_DENY_SOUND))
        );
        assert_eq!(
            voice.radar_retarget_sound,
            Some(AssetRef::from(RADAR_RETARGET_SOUND))
        );
        assert_eq!(voice.safety_on_sound, Some(AssetRef::from(SAFETY_ON_SOUND)));
        assert_eq!(voice.warn_lock_sound, Some(AssetRef::from(WARN_LOCK_SOUND)));
        assert_eq!(voice.ammo_dry_sound, Some(AssetRef::from(AMMO_DRY_SOUND)));
        assert_eq!(voice.warn_hull_sound, Some(AssetRef::from(WARN_HULL_SOUND)));
        assert_eq!(
            voice.kill_confirm_sound,
            Some(AssetRef::from(KILL_CONFIRM_SOUND))
        );
        assert_eq!(
            voice.torpedo_closing_sound,
            Some(AssetRef::from(TORPEDO_CLOSING_SOUND))
        );
        assert_eq!(voice.rcs_loop_sound, Some(AssetRef::from(RCS_LOOP_SOUND)));
    }

    /// The script follows the objects, whatever the builder deleted.
    ///
    /// A handler naming an id nothing spawns is a lint ERROR and the loader
    /// refuses the scenario over it, so a document that lost its pickets, its
    /// beacons or its player ship has to lose their handlers too.
    #[test]
    fn the_script_only_names_what_the_range_spawns() {
        let flown = LoweredFleet {
            player: LoweredShip {
                id: "ship_1".to_string(),
                ..default()
            },
            standing: vec![],
        };
        let stripped: Vec<ScenarioObjectConfig> =
            default_world_objects(Some(&range_test_catalog()))
                .into_iter()
                .filter(|object| {
                    !object.base.id.starts_with("picket_") && !object.base.id.starts_with("beacon_")
                })
                .collect();
        let ranges = [
            ("the whole range, flown", objects()),
            (
                "a save with no ship to fly it",
                sandbox_objects(
                    default_world_objects(Some(&range_test_catalog())),
                    &LoweredFleet::default(),
                    Range {
                        flight: false,
                        ..sandbox()
                    },
                    &[],
                    &TargetingSettings::default(),
                    no_stock(),
                ),
            ),
            (
                "a save whose pickets and beacons were deleted",
                sandbox_objects(
                    stripped,
                    &flown,
                    Range {
                        flight: false,
                        ..sandbox()
                    },
                    &[],
                    &TargetingSettings::default(),
                    no_stock(),
                ),
            ),
        ];

        for (what, objects) in ranges {
            let events = range_events(
                sandbox(),
                objects,
                default_script(Some(&crate::node::test_rocks())),
            );
            let defined = defined_ids(&events);
            let mut dangling: Vec<String> = referenced_ids(&events)
                .difference(&defined)
                .cloned()
                .collect();
            dangling.sort();
            assert!(
                dangling.is_empty(),
                "{what}: the script names {dangling:?}, which the range never spawns"
            );
        }
    }

    fn find(objects: &[ScenarioObjectConfig], id: &str) -> ScenarioObjectConfig {
        objects
            .iter()
            .find(|object| object.base.id == id)
            .unwrap_or_else(|| panic!("the sandbox spawns '{id}'"))
            .clone()
    }

    /// Lower whatever world stands in `world`, through the same path the
    /// hand-off takes.
    fn lower(world: &mut World) -> Vec<ScenarioObjectConfig> {
        world
            .run_system_once(|context: Res<EditContext>, q_objects: ObjectNodes| {
                world_objects(&context, &q_objects, Some(&range_test_catalog()))
            })
            .expect("the lowering runs")
    }

    /// Everything the hand-off spawns from the document: the world's objects,
    /// and the fleet standing among them.
    fn lower_range(world: &mut World) -> Vec<ScenarioObjectConfig> {
        world
            .run_system_once(
                |context: Res<EditContext>,
                 q_objects: ObjectNodes,
                 q_ships: Query<(Entity, &NodeId, &ShipNode, &Transform)>,
                 nodes: SectionNodes| {
                    sandbox_objects(
                        world_objects(&context, &q_objects, Some(&range_test_catalog())),
                        &lower_fleet(&q_ships, &nodes),
                        sandbox(),
                        &[],
                        &TargetingSettings::default(),
                        no_stock(),
                    )
                },
            )
            .expect("the lowering runs")
    }

    /// Stand the default range up in `world` as document nodes.
    fn stand_up_document(world: &mut World) {
        world.init_resource::<EditContext>();
        world.init_resource::<SelectedNode>();
        world
            .run_system_once(ensure_document)
            .expect("the document is created");
    }

    /// The hand-off reads the DOCUMENT, and the document says the same thing
    /// the constants used to. This is what makes the editor's tree the source
    /// of the range rather than a view onto a table beside it.
    #[test]
    fn the_seeded_document_lowers_to_the_range_it_stood_up() {
        let mut world = World::new();
        world.insert_resource(range_test_catalog());
        stand_up_document(&mut world);

        let lowered = lower_range(&mut world);

        // The hulls go round through the ship half and the rest through the
        // object half, and the range they land in is the one that was seeded.
        let mut got: Vec<String> = lowered
            .iter()
            .map(|object| object.base.id.clone())
            .filter(|id| id != PLAYER_ID)
            .collect();
        got.sort();
        let mut want: Vec<String> = default_world_objects(Some(&range_test_catalog()))
            .iter()
            .map(|object| object.base.id.clone())
            .collect();
        want.sort();
        assert_eq!(got, want);

        // The pose comes off the node's transform, so dragging a rock moves
        // the rock the scenario spawns.
        let planetoid = find(&lowered, "planetoid");
        assert_eq!(
            planetoid.base.position,
            Meters3::from_engine(PLANETOID_POSITION)
        );

        // And what makes a picket a picket rides along with it: the wake
        // handler flips a NEUTRAL ship to hostile, and the leash is what
        // stops the woken one chasing across the whole range.
        let ScenarioObjectKind::Spaceship(picket) = &find(&lowered, "picket_warden").kind else {
            panic!("'picket_warden' should be a spaceship");
        };
        assert_eq!(picket.allegiance, Some(Allegiance::Neutral));
        let SpaceshipController::AI(pilot) = &picket.controller else {
            panic!("a picket has a live AI pilot");
        };
        assert_eq!(pilot.leash, Some(Meters(4000.0)));

        let ScenarioObjectKind::Spaceship(hulk) = &find(&lowered, "hulk_0").kind else {
            panic!("'hulk_0' should be a spaceship");
        };
        assert!(
            matches!(hulk.controller, SpaceshipController::None),
            "and a target hulk still has nobody at the controls"
        );
    }

    /// An emptied range is an EMPTY range. The lowering keys on the document
    /// existing, never on it holding anything: "empty means refill" would
    /// resurrect every rock the player deleted the moment they pressed Play.
    #[test]
    fn a_world_the_player_emptied_stays_empty() {
        let mut world = World::new();
        stand_up_document(&mut world);
        let standing: Vec<Entity> = world
            .query_filtered::<Entity, Or<(With<ObjectNode>, With<ShipNode>)>>()
            .iter(&world)
            .collect();
        for node in standing {
            world.despawn(node);
        }

        assert!(
            lower(&mut world).is_empty(),
            "the document is the range, including when it is bare"
        );
        assert_eq!(
            lower_range(&mut world)
                .iter()
                .map(|object| object.base.id.as_str())
                .collect::<Vec<_>>(),
            vec![PLAYER_ID],
            "and all that is left to spawn is the hull the player arrives in"
        );
    }

    /// Before there is a document there is still a scenario to register: the
    /// hand-off is wired at asset-load, long before the editor is entered, and
    /// the Scenario path can be taken without opening the editor at all.
    #[test]
    fn without_a_document_the_stock_range_stands_in() {
        let mut world = World::new();
        world.init_resource::<EditContext>();

        let lowered = lower(&mut world);

        assert_eq!(
            lowered.len(),
            default_world_objects(Some(&range_test_catalog())).len()
        );
    }

    /// The planetoid's surface radius and its well, recomputed from the
    /// authored config exactly as the engine derives them.
    fn planetoid_reach() -> (f32, GravityWell) {
        let settings = GravitySettings::default();
        let ScenarioObjectKind::Planet(config) = planetoid().kind else {
            panic!("the planetoid is a planet");
        };
        let body_radius = config.body_radius().to_engine();
        (
            body_radius,
            GravityWell::from_mass(PLANETOID_MASS, body_radius, &settings),
        )
    }

    /// The bug this layout exists to fix: the player used to spawn inside the
    /// planetoid's sphere of influence AND within ~60u of its real surface,
    /// and simply fell into it. Both bounds are derived here rather than
    /// asserted as distances, so retuning the mass or the radius re-checks the
    /// spawn instead of silently re-breaking it.
    #[test]
    fn the_spawn_is_clear_of_the_planetoid() {
        let (body_radius, well) = planetoid_reach();
        let distance = RANGE_ORIGIN.distance(PLANETOID_POSITION);

        assert!(
            distance > well.soi_radius,
            "the spawn ({distance:.0}u out) must sit outside the planetoid's \
             {:.0}u sphere of influence - inside it the ship falls in on its own",
            well.soi_radius
        );
        // And with room to spare, not one unit outside: the SOI edge is where
        // the pull starts, not where the trouble starts.
        assert!(
            distance > well.soi_radius + 200.0,
            "the spawn wants clear air past the SOI edge, not a hairline"
        );
        assert!(
            distance > body_radius * 2.0,
            "the drawn planetoid reaches {body_radius:.0}u; the spawn must not \
             be parked against it"
        );
    }

    /// Nothing is authored past the camera's far plane, measured from the
    /// spawn: a body beyond it is simply not drawn, so a "landmark" out there
    /// is an invisible one.
    #[test]
    fn the_whole_range_is_inside_the_camera_far_plane() {
        for object in objects() {
            let distance = RANGE_ORIGIN.distance(object.base.position.to_engine());
            assert!(
                distance < CAMERA_FAR,
                "'{}' is {distance:.0}u from the spawn, past the {CAMERA_FAR:.0}u far plane",
                object.base.id
            );
        }
        // The belts are scattered, so check their corners instead.
        for belt in &BELTS {
            for corner in [belt.min, belt.max] {
                let distance = RANGE_ORIGIN.distance(corner);
                assert!(
                    distance < CAMERA_FAR,
                    "belt '{}' reaches {distance:.0}u, past the far plane",
                    belt.id_prefix
                );
            }
        }
    }

    /// Hand-placed bodies stay OUT of the scatter boxes. `ScatterObjects`
    /// separates its rocks from each other and from earlier belts, but it
    /// knows nothing about the hulks, pickets and beacons - and two
    /// overlapping dynamic bodies are shoved apart on the first physics step
    /// hard enough to damage each other, so a hulk dropped in a belt would
    /// come apart as the scenario loads.
    #[test]
    fn hand_placed_bodies_stay_out_of_the_belts() {
        for object in objects() {
            // The player is at the origin, clear of both boxes; the planetoid
            // is checked by size below.
            for belt in &BELTS {
                let position = object.base.position.to_engine();
                let inside = (belt.min.cmple(position) & belt.max.cmpge(position)).all();
                assert!(
                    !inside,
                    "'{}' sits inside belt '{}' and would be shoved apart at spawn",
                    object.base.id, belt.id_prefix
                );
            }
        }

        // Zero-velocity mobile rocks cannot start inside the planetoid's
        // well. Cover the entire box and the widest derived rock collider.
        let (_, well) = planetoid_reach();
        for belt in &BELTS {
            let nearest = PLANETOID_POSITION.clamp(belt.min, belt.max);
            let gap = PLANETOID_POSITION.distance(nearest);
            let required = well.soi_radius + belt.radius.1 * ASTEROID_GEOMETRIC_FACTOR_MAX;
            assert!(
                gap > required,
                "belt '{}' comes within {gap:.0}u of the planetoid's centre, \
                 under its {required:.0}u well plus maximum rock reach",
                belt.id_prefix
            );
        }
    }

    /// The range's belts draw the rock designs the base manifest names, one
    /// per kind; with no base rock designs the range has no belts at all.
    #[test]
    fn the_range_belts_draw_the_named_rock_designs_and_a_base_free_range_has_none() {
        fn belt_designs(script: &[ScenarioEventConfig]) -> Vec<Vec<(String, String)>> {
            script
                .iter()
                .flat_map(|event| &event.actions)
                .filter_map(|action| match action {
                    EventActionConfig::ScatterObjects(scatter) => Some(
                        scatter
                            .asteroid_designs
                            .iter()
                            .map(|(design, kind, _)| (kind.to_string(), design.to_string()))
                            .collect(),
                    ),
                    _ => None,
                })
                .collect()
        }
        let pairs = [
            (KIND_ROCK, "granite/granite"),
            (KIND_METAL, "base/metal"),
            (KIND_ICE, "base/ice"),
            (KIND_CARBON, "base/carbon"),
        ];
        let rocks = RockDesigns::checked(pairs, |design| {
            pairs
                .iter()
                .find(|(_, id)| *id == design.as_str())
                .map(|(kind, _)| *kind)
        })
        .expect("four designs of their own kinds");

        let belts = belt_designs(&default_script(Some(&rocks)));
        assert_eq!(belts.len(), BELTS.len());
        for mix in belts {
            for (kind, design) in mix {
                assert_eq!(
                    Some(design.as_str()),
                    rocks.design(&kind).map(|id| id.as_str())
                );
            }
        }
        assert!(belt_designs(&default_script(None)).is_empty());
    }

    /// Every rock belt keeps its copies apart, sized on the WIDEST pair of
    /// rocks it can draw. Without this a belt explodes as it spawns.
    #[test]
    fn every_belt_separates_its_widest_rocks() {
        for belt in &BELTS {
            let widest = belt.radius.1 * ASTEROID_GEOMETRIC_FACTOR_MAX;
            assert!(
                belt.separation >= widest * 2.0,
                "belt '{}' separates by {}u but can draw two {widest:.0}u rocks",
                belt.id_prefix,
                belt.separation
            );
        }
    }

    /// The targets are inert: bare hull, nobody driving, no side. A weapon
    /// section on one of these would make it a combatant that the integrity
    /// layer can neutralize, and a controller would make it fly away.
    #[test]
    fn the_target_hulks_are_unarmed_and_unpiloted() {
        let objects = objects();
        let hulks: Vec<&ScenarioObjectConfig> = objects
            .iter()
            .filter(|object| object.base.id.starts_with("hulk_"))
            .collect();
        assert_eq!(hulks.len(), HULK_POSITIONS.len(), "every hulk spawns");

        for hulk in hulks {
            let ScenarioObjectKind::Spaceship(ship) = &hulk.kind else {
                panic!("'{}' should be a spaceship", hulk.base.id);
            };
            assert!(
                matches!(ship.controller, SpaceshipController::None),
                "'{}' must have nobody driving it",
                hulk.base.id
            );
            assert_eq!(ship.allegiance, None, "'{}' takes no side", hulk.base.id);
            let ShipDesignSource::Inline(hull) = &ship.design else {
                panic!("'{}' authors its hull inline", hulk.base.id);
            };
            assert!(
                hull.sections.iter().all(|section| matches!(
                    &section.source,
                    SectionSource::Prototype { id, .. } if id.contains("hull")
                )),
                "'{}' is hull only",
                hulk.base.id
            );
        }
    }

    /// A picket is dormant because it is NEUTRAL, not because it is asleep: it
    /// spawns with a live AI pilot, and the AI finds nothing to shoot while it
    /// takes no side. Both wake routes must then flip it to Enemy - one for
    /// the lock, one for the trip sphere - or half the promise is missing.
    #[test]
    fn every_picket_spawns_neutral_and_wakes_two_ways() {
        let objects = objects();
        let events = events();

        for picket in &PICKETS {
            let ScenarioObjectKind::Spaceship(ship) = &find(&objects, picket.id).kind else {
                panic!("'{}' should be a spaceship", picket.id);
            };
            assert_eq!(
                ship.allegiance,
                Some(Allegiance::Neutral),
                "'{}' must spawn neutral - that IS its dormancy",
                picket.id
            );
            assert!(
                matches!(ship.controller, SpaceshipController::AI(_)),
                "'{}' carries a live AI pilot while dormant",
                picket.id
            );
            let ShipDesignSource::Inline(hull) = &ship.design else {
                panic!("'{}' authors its hull inline", picket.id);
            };
            assert!(
                hull.sections.iter().any(|section| matches!(
                    &section.source,
                    SectionSource::Prototype { id, .. } if id.contains("turret")
                )),
                "'{}' has something to fight with once woken",
                picket.id
            );

            let wakes: Vec<&ScenarioEventConfig> = events
                .iter()
                .filter(|event| {
                    event.actions.iter().any(|action| {
                        matches!(
                            action,
                            EventActionConfig::SetAllegiance(set)
                                if set.id == picket.id && set.allegiance == Allegiance::Enemy
                        )
                    })
                })
                .collect();
            // EventConfig has no PartialEq, so match the two shapes by hand.
            let names: Vec<&EventConfig> = wakes.iter().map(|event| &event.name).collect();
            assert!(
                names
                    .iter()
                    .any(|name| matches!(name, EventConfig::OnCombatLockStart)),
                "'{}' wakes when the player paints it: {names:?}",
                picket.id
            );
            assert!(
                names
                    .iter()
                    .any(|name| matches!(name, EventConfig::OnEnter)),
                "'{}' wakes when the player crowds it: {names:?}",
                picket.id
            );
        }

        // Each trip sphere is actually created, or the OnEnter half never fires.
        let areas: Vec<String> = events
            .iter()
            .flat_map(|event| &event.actions)
            .filter_map(|action| match action {
                EventActionConfig::CreateScenarioArea(area) => Some(area.id.clone()),
                _ => None,
            })
            .collect();
        for picket in &PICKETS {
            assert!(
                areas.contains(&trip_area_id(picket)),
                "'{}' has no trip sphere: {areas:?}",
                picket.id
            );
        }
    }

    /// Exactly one picket carries the lance, and it keeps its PDC.
    ///
    /// Both halves matter. One, because a range that opens three spinal
    /// charges on you is a range you stop exploring; and the PDC, because a
    /// lance-only picket is harmless the moment you are inside its cone,
    /// which teaches the wrong lesson about closing with one.
    #[test]
    fn one_picket_mounts_the_lance_and_still_carries_its_pdc() {
        let objects = default_world_objects(Some(&range_test_catalog()));
        let mut armed = Vec::new();

        for picket in &PICKETS {
            let ScenarioObjectKind::Spaceship(ship) = &find(&objects, picket.id).kind else {
                panic!("'{}' should be a spaceship", picket.id);
            };
            let ShipDesignSource::Inline(hull) = &ship.design else {
                panic!("'{}' authors its hull inline", picket.id);
            };
            let mounts = |prototype: &str| {
                hull.sections.iter().any(|section| {
                    matches!(&section.source, SectionSource::Prototype { id, .. } if id == prototype)
                })
            };

            assert!(
                mounts("base/pdc_kinetic_turret_section"),
                "'{}' keeps its PDC whatever else it carries",
                picket.id
            );
            assert_eq!(
                mounts("base/railgun_lance_section"),
                picket.spinal,
                "'{}' carries a lance exactly when it is spinal",
                picket.id
            );
            if picket.spinal {
                armed.push(picket.id);
            }
        }

        assert_eq!(
            armed,
            ["picket_lance"],
            "one lance in the sandbox, not three"
        );
    }

    /// Every beacon swaps the sky when the player flies through it, and the
    /// two of them cover both shipped cubemaps - one out, one back.
    #[test]
    fn the_beacons_swap_the_sky_both_ways() {
        let events = events();
        let swaps: Vec<String> = events
            .iter()
            .filter(|event| matches!(event.name, EventConfig::OnEnter))
            .flat_map(|event| &event.actions)
            .filter_map(|action| match action {
                EventActionConfig::SetSkybox(skybox) => skybox.cubemap.path().map(str::to_string),
                _ => None,
            })
            .collect();

        for beacon in &SKY_BEACONS {
            assert!(
                swaps.iter().any(|path| path == beacon.cubemap),
                "'{}' installs {}: {swaps:?}",
                beacon.id,
                beacon.cubemap
            );
        }
        assert_eq!(
            swaps.len(),
            SKY_BEACONS.len(),
            "one swap per beacon, no strays"
        );
    }

    /// The sandbox never ends. Nothing completes an objective, nothing
    /// declares a Victory, and the only scenario it ever chains to is itself -
    /// the retry the DEFEAT overlay offers.
    #[test]
    fn the_sandbox_has_no_ending_but_death_offers_a_retry() {
        let events = events();
        let actions: Vec<&EventActionConfig> =
            events.iter().flat_map(|event| &event.actions).collect();

        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, EventActionConfig::ObjectiveComplete(_))),
            "nothing in a sandbox is ever complete"
        );
        assert!(
            actions.iter().any(|action| matches!(
                action,
                EventActionConfig::Objective(objective) if objective.message.contains("F1")
            )),
            "the standing objective names the way out"
        );

        let outcomes: Vec<ScenarioOutcomeKind> = actions
            .iter()
            .filter_map(|action| match action {
                EventActionConfig::Outcome(outcome) => Some(outcome.outcome),
                _ => None,
            })
            .collect();
        assert!(
            !outcomes.is_empty() && outcomes.iter().all(|k| *k == ScenarioOutcomeKind::Defeat),
            "death is the only outcome the range declares: {outcomes:?}"
        );

        let chains: Vec<&NextScenarioActionConfig> = actions
            .iter()
            .filter_map(|action| match action {
                EventActionConfig::NextScenario(next) => Some(next),
                _ => None,
            })
            .collect();
        assert!(!chains.is_empty(), "death queues a retry");
        for next in chains {
            assert_eq!(
                next.scenario_id, SANDBOX_ID,
                "the range only ever chains back to itself"
            );
            assert!(
                next.linger,
                "the retry waits for the player's Retry, it does not cut"
            );
        }
    }

    /// The Play hand-off is where a PICKED ref stops being a ref. The picker
    /// writes what a save needs - `dep://<bundle>/<file>` - and the sandbox is
    /// merged with nothing, so an unresolved ref reaches the asset server as an
    /// unknown source and the range comes up with no sky at all. The regression
    /// is the resolver going uncalled, not the resolver being wrong, so this
    /// runs the real system.
    #[test]
    fn play_hands_off_a_picked_sky_the_asset_server_can_actually_load() {
        use nova_assets::prelude::EnabledMods;
        use nova_modding::prelude::{
            BundleAsset, CatalogEntry, InstalledCatalog, ModEntry, ModMeta,
        };

        let mut world = World::new();
        let mut bundles = Assets::<BundleAsset>::default();
        let bundle = bundles.add(BundleAsset {
            content: vec![],
            nova_files: vec![],
            meta: ModMeta::default(),
            new_game_scenario: None,
            training_scenario: None,
            rock_designs: None,
            resources: vec!["textures/cubemap_alt.png".to_string()],
            resource_base: "base".to_string(),
        });
        let mut catalogs = Assets::<InstalledCatalog>::default();
        catalogs.add(InstalledCatalog {
            entries: vec![CatalogEntry {
                decl: ModEntry {
                    id: "base".to_string(),
                    bundle: "base/base.bundle.ron".to_string(),
                    base: true,
                },
                bundle: Some(bundle),
            }],
        });
        world.insert_resource(bundles);
        world.insert_resource(catalogs);
        world.insert_resource(EnabledMods(["base".to_string()].into_iter().collect()));
        world.insert_resource(GameScenarios::default());
        world.init_resource::<EditContext>();
        world.init_resource::<SelectedNode>();
        world.run_system_once(ensure_document).expect("a document");

        let scenario = world.resource::<EditContext>().path[0];
        world.entity_mut(scenario).insert(ScenarioNode {
            cubemap: AssetRef::from("dep://base/textures/cubemap_alt.png"),
            ..default()
        });
        world
            .run_system_once(setup_scenario)
            .expect("Play hands off");

        assert_eq!(
            world.resource::<GameScenarios>()[SANDBOX_ID].cubemap.path(),
            Some("base/textures/cubemap_alt.png"),
            "the sky the builder picked is handed off as a path that loads"
        );
    }

    /// Play and Retry use the EditorPlay lane, not the standalone load gate.
    #[test]
    fn play_hands_off_an_editor_play_load() {
        use nova_assets::prelude::EnabledMods;
        use nova_modding::prelude::{BundleAsset, InstalledCatalog};

        #[derive(Resource, Default)]
        struct Launches(Vec<HullAdmissionType>);

        let mut world = World::new();
        world.insert_resource(Assets::<BundleAsset>::default());
        world.insert_resource(Assets::<InstalledCatalog>::default());
        world.insert_resource(EnabledMods::default());
        world.insert_resource(GameScenarios::default());
        world.init_resource::<EditContext>();
        world.init_resource::<SelectedNode>();
        world.init_resource::<Launches>();
        world.add_observer(|load: On<LoadScenario>, mut launches: ResMut<Launches>| {
            launches.0.push(load.1);
        });
        world.run_system_once(ensure_document).expect("a document");

        world
            .run_system_once(setup_scenario)
            .expect("Play hands off");
        world.flush();

        assert_eq!(
            world.resource::<Launches>().0,
            vec![HullAdmissionType::EditorPlay]
        );
    }

    #[test]
    fn play_spawns_every_rough_section_at_its_editor_pose() {
        use avian3d::prelude::{ColliderOf, ComputedMass, LinearVelocity};
        use nova_events::{
            engine::{EventAction, EventWorld},
            prelude::{EntityId, GameEventInfo},
        };
        use nova_gameplay::{
            prelude::{
                CargoCanisterIdAllocator, ConnectedTo, ControllerSectionMarker, GameObjectives,
                PlayerSpaceshipMarker, SectionMarker, ThrusterSectionMarker,
            },
            test_support::{settle, unfinished_integrity_physics_app},
        };
        use nova_scenario::objects::spaceship::SpaceshipPlugin;
        use nova_ship::prelude::*;

        use crate::node::{insert_ship_node, spawn_section_node, NextChildOrdinal};

        let mut editor = crate::project::tests::project_app();
        editor.init_resource::<Assets<nova_modding::prelude::BundleAsset>>();
        editor.init_resource::<Assets<nova_modding::prelude::InstalledCatalog>>();
        editor.init_resource::<nova_assets::prelude::EnabledMods>();
        let scenario = editor.world().resource::<EditContext>().path[0];
        editor
            .world_mut()
            .entity_mut(scenario)
            .despawn_related::<Children>();
        let port = SectionConfig {
            base: BaseSectionConfig {
                id: "port".into(),
                health: 100.0,
                link_points: unit_cube_link_points()
                    .into_iter()
                    .filter(|point| point.normal != Vec3::NEG_Z)
                    .collect(),
                ..default()
            },
            kind: SectionKind::Docking(DockingSectionConfig::default()),
        };
        let hull = SectionConfig {
            base: BaseSectionConfig {
                id: "plate".into(),
                health: 100.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        let mut core = hull.clone();
        core.base.id = "core".into();
        core.base.link_points = unit_cube_link_points();
        let mut catalog = range_test_catalog();
        catalog.0.extend([port.clone(), hull.clone(), core.clone()]);
        editor.insert_resource(catalog.clone());
        let ship = editor
            .world_mut()
            .run_system_once(move |mut commands: Commands| {
                insert_ship_node(
                    &mut commands,
                    scenario,
                    NodeId("rough".into()),
                    ShipNode {
                        driver: ShipDriver::Player,
                        ..default()
                    },
                    Transform::from_xyz(400.0, 0.0, 0.0),
                )
            })
            .unwrap();
        let expected = editor
            .world_mut()
            .run_system_once(
                move |mut commands: Commands, mut ordinals: Query<&mut NextChildOrdinal>| {
                    [&port, &core, &hull, &hull, &hull]
                        .into_iter()
                        .zip([
                            Transform::IDENTITY,
                            Transform::from_translation(Vec3::X),
                            Transform::from_translation(Vec3::NEG_Z),
                            Transform::from_translation(Vec3::new(0.25, 0.0, -0.5))
                                .with_rotation(Quat::from_rotation_y(0.2)),
                            Transform::from_translation(Vec3::X * 50.0),
                        ])
                        .map(|(config, pose)| {
                            (
                                spawn_section_node(
                                    &mut commands,
                                    &mut ordinals,
                                    ship,
                                    config,
                                    pose,
                                    vec![],
                                ),
                                pose,
                            )
                        })
                        .collect::<Vec<_>>()
                },
            )
            .unwrap();
        let expected: std::collections::BTreeMap<_, _> = expected
            .into_iter()
            .map(|(entity, pose)| {
                (
                    editor.world().get::<NodeId>(entity).unwrap().0.clone(),
                    pose,
                )
            })
            .collect();
        assert_eq!(expected.len(), 5, "fresh IDs for repeated parts");
        editor.add_plugins(bevy::state::app::StatesPlugin);
        editor.init_state::<crate::ExampleStates>();
        editor.add_observer(crate::placement::continue_to_simulation);
        let button = editor.world_mut().spawn_empty().id();
        editor
            .world_mut()
            .trigger(bevy::ui_widgets::Activate { entity: button });
        editor.world_mut().flush();
        assert!(
            matches!(
                editor.world().resource::<NextState<crate::ExampleStates>>(),
                NextState::Pending(crate::ExampleStates::Scenario)
            ),
            "{:?}",
            editor
                .world()
                .resource::<crate::config::EditorStatus>()
                .line()
        );
        editor.init_resource::<GameScenarios>();
        editor.world_mut().run_system_once(setup_scenario).unwrap();
        let range = editor.world().resource::<GameScenarios>()[SANDBOX_ID].clone();
        let action = range.events.iter().flat_map(|event| &event.actions).find(|action| {
            matches!(action, EventActionConfig::SpawnScenarioObject(object) if object.base.id == PLAYER_ID)
        }).unwrap().clone();
        let EventActionConfig::SpawnScenarioObject(object) = &action else {
            unreachable!()
        };
        let ScenarioObjectKind::Spaceship(ship) = &object.kind else {
            panic!("expected a ship")
        };
        assert!(matches!(ship.controller, SpaceshipController::Player(_)));
        let (resolved, faults) =
            resolve_ship_design(&ship.design, &GameShipDesigns::default(), &catalog);
        assert!(faults.is_empty(), "{faults:?}");
        let parts: Vec<_> = resolved
            .sections
            .iter()
            .map(|section| PlacedPart {
                position: section.position,
                rotation: section.rotation,
                link_points: &section.config.base.link_points,
                footprint: *SectionFootprint::from_collider(
                    section.config.base.collider.unwrap_or_default(),
                ),
                exit: exit_normal(&section.config.kind),
            })
            .collect();
        let (structure, _, cells) = read_structure(&parts);
        assert!(!blocked_exits(&structure, &ship_exits(&parts, &cells)).is_empty());

        let mut runtime = unfinished_integrity_physics_app();
        runtime.add_plugins((
            PDControllerPlugin,
            SpaceshipSectionPlugin { render: false },
            SpaceshipPlugin,
            NovaFlightPlugin,
        ));
        runtime.init_resource::<NovaEventWorld>();
        runtime.init_resource::<GameObjectives>();
        runtime.init_resource::<CargoCanisterIdAllocator>();
        runtime.insert_resource(catalog);
        runtime.insert_resource(LaunchAdmission(HullAdmissionType::EditorPlay));
        runtime.finish();
        action.action(
            &mut runtime.world_mut().resource_mut::<NovaEventWorld>(),
            &GameEventInfo::default(),
        );
        NovaEventWorld::state_to_world_system(runtime.world_mut());
        settle(&mut runtime);
        let world = runtime.world_mut();
        let root = world
            .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .single(world)
            .unwrap();
        assert!(world.get::<SandboxShipTopology>(root).is_some());
        assert!(world
            .get::<ComputedMass>(root)
            .is_some_and(|mass| mass.value().is_finite() && mass.value() > 0.0));
        assert!(world.get::<LinearVelocity>(root).unwrap().0.is_finite());
        let mut sections = world.query_filtered::<(&EntityId, &Transform, &ColliderOf, &ConnectedTo), With<SectionMarker>>();
        let mut actual = std::collections::BTreeMap::new();
        let mut degrees = Vec::new();
        for (id, pose, collider, edges) in sections.iter(world) {
            assert_eq!(collider.body, root);
            assert!(actual.insert(id.0.clone(), *pose).is_none());
            degrees.push(edges.len());
        }
        degrees.sort_unstable();
        assert_eq!(
            degrees,
            [0, 0, 0, 1, 1],
            "only the clear port-to-core joint is retained"
        );
        assert_eq!(actual, expected);
        assert_eq!(world.query_filtered::<Entity, Or<(With<ControllerSectionMarker>, With<ThrusterSectionMarker>)>>().iter(world).count(), 0);
    }

    /// Every non-empty standing design in the document flies beside the
    /// player, at the stage offset the builder dragged it to, carrying the
    /// side and the pilot its node holds. Before this only the player's ship
    /// was lowered, so a second ship simply never spawned - and the side was
    /// hard-coded here, so a picket lost its leash on the way through.
    #[test]
    fn standing_ships_spawn_at_their_stage_offset_with_their_own_orders() {
        let section = SpaceshipSectionConfig {
            id: "hull_1".to_string(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype("base/light_hull_section"),
        };
        let fleet = LoweredFleet {
            player: LoweredShip::default(),
            standing: vec![
                LoweredShip {
                    id: "ship_2".to_string(),
                    driver: ShipDriver::Ai,
                    allegiance: Some(Allegiance::Neutral),
                    pilot: AIControllerConfig {
                        leash: Some(Meters(4000.0)),
                        ..default()
                    },
                    sections: vec![section.clone()],
                    position: Vec3::new(24.0, 0.0, 0.0),
                    ..default()
                },
                LoweredShip {
                    id: "hulk_0".to_string(),
                    driver: ShipDriver::Adrift,
                    sections: vec![section],
                    ..default()
                },
                // A blank Add Ship left in the document: a decision not yet
                // made, not a zero-section spaceship to load.
                LoweredShip {
                    id: "ship_3".to_string(),
                    ..default()
                },
            ],
        };

        let objects = sandbox_objects(
            default_world_objects(Some(&range_test_catalog())),
            &fleet,
            sandbox(),
            &[],
            &TargetingSettings::default(),
            no_stock(),
        );
        let escort = find(&objects, "ship_2");
        assert_eq!(
            escort.base.position,
            Meters3::from_engine(Vec3::new(24.0, 0.0, 0.0))
        );
        let ScenarioObjectKind::Spaceship(ship) = &escort.kind else {
            panic!("'ship_2' should be a spaceship");
        };
        assert_eq!(
            ship.allegiance,
            Some(Allegiance::Neutral),
            "the side the node holds is the side it spawns on"
        );
        let SpaceshipController::AI(pilot) = &ship.controller else {
            panic!("an AI-driver design is driven by the AI, as its node says");
        };
        assert_eq!(
            pilot.leash,
            Some(Meters(4000.0)),
            "and the pilot's standing orders survive the trip through the document"
        );

        let ScenarioObjectKind::Spaceship(hulk) = &find(&objects, "hulk_0").kind else {
            panic!("'hulk_0' should be a spaceship");
        };
        assert!(
            matches!(hulk.controller, SpaceshipController::None),
            "a hull with nobody at the controls spawns with nobody at the controls"
        );

        assert!(
            !objects.iter().any(|object| object.base.id == "ship_3"),
            "an empty design spawns nothing"
        );
    }

    /// A ship turned on the stage launches turned. The lowering used to hand
    /// every ship `Quat::IDENTITY`, so the turn rings moved the hull in the
    /// editor and nothing at all in flight.
    #[test]
    fn a_ships_heading_survives_the_hand_off() {
        let section = SpaceshipSectionConfig {
            id: "hull_1".to_string(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype("base/light_hull_section"),
        };
        let heading = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let listing = Quat::from_rotation_z(std::f32::consts::FRAC_PI_4);
        let fleet = LoweredFleet {
            player: LoweredShip {
                sections: vec![section.clone()],
                rotation: heading,
                ..default()
            },
            standing: vec![LoweredShip {
                id: "ship_2".to_string(),
                sections: vec![section],
                position: Vec3::new(24.0, 0.0, 0.0),
                rotation: listing,
                ..default()
            }],
        };

        let objects = sandbox_objects(
            default_world_objects(Some(&range_test_catalog())),
            &fleet,
            sandbox(),
            &[],
            &TargetingSettings::default(),
            no_stock(),
        );
        assert_eq!(
            find(&objects, PLAYER_ID).base.rotation,
            heading,
            "the player's own heading is the player's own"
        );
        let escort = find(&objects, "ship_2");
        assert_eq!(escort.base.rotation, listing);
        assert_eq!(
            escort.base.position,
            Meters3::from_engine(Vec3::new(24.0, 0.0, 0.0)),
            "and turning a ship does not move it"
        );
    }

    /// A ship's pose is its own. The player's ship used to ANCHOR the fleet -
    /// its own translation was subtracted from every ship's - so dragging the
    /// only ship in a document moved nothing, and dragging the player moved
    /// every other ship instead of itself.
    #[test]
    fn each_ship_flies_from_where_it_was_dragged() {
        let mut world = World::new();
        let player_at = Vec3::new(60.0, 10.0, -20.0);
        let escort_at = Vec3::new(84.0, 10.0, -20.0);
        world.spawn((
            NodeId("ship_1".to_string()),
            ShipNode {
                driver: ShipDriver::Player,
                ..default()
            },
            Transform::from_translation(player_at),
        ));
        world.spawn((
            NodeId("ship_2".to_string()),
            ShipNode {
                driver: ShipDriver::Ai,
                ..default()
            },
            Transform::from_translation(escort_at),
        ));

        let fleet = world
            .run_system_once(
                |q_ships: Query<(Entity, &NodeId, &ShipNode, &Transform)>, nodes: SectionNodes| {
                    let fleet = lower_fleet(&q_ships, &nodes);
                    (
                        fleet.player.position,
                        fleet
                            .standing
                            .iter()
                            .map(|ship| ship.position)
                            .collect::<Vec<_>>(),
                    )
                },
            )
            .expect("the lowering runs");

        assert_eq!(
            fleet.0, player_at,
            "the player's ship stands where it was left, not at the range origin"
        );
        assert_eq!(
            fleet.1,
            vec![escort_at],
            "and an escort's pose is its own, not an offset from the player's"
        );
    }

    /// What you see in the editor is what you fly: the skin toggle rides
    /// the hand-off, so a ship built with a skin does not come up bare.

    /// The hand-derived 300 m this replaced was sized against the beacon the
    /// stock range happened to ship with, so dragging one further out dropped
    /// it off the lock list with nothing on screen to say why.
    #[test]
    fn a_beacon_dragged_further_out_still_signs_big_enough_to_lock() {
        let targeting = TargetingSettings::default();
        let mut objects = objects();
        let far = Meters3::new(0.0, 0.0, -12_000.0);
        let deepest = objects
            .iter_mut()
            .rfind(|object| matches!(object.kind, ScenarioObjectKind::Beacon(_)))
            .expect("the range ships beacons");
        deepest.base.position = far;
        for object in &mut objects {
            if let ScenarioObjectKind::Beacon(beacon) = &mut object.kind {
                beacon.lock_signature = None;
            }
        }

        sign_beacons(&mut objects, RANGE_ORIGIN, &[], &targeting);

        for object in &objects {
            let ScenarioObjectKind::Beacon(beacon) = &object.kind else {
                continue;
            };
            let signature = beacon.lock_signature.expect("every beacon is signed");
            let lock_range = signature.to_engine() * targeting.signature_range_per_unit;
            let stands_at = object.base.position.to_engine().distance(RANGE_ORIGIN);
            assert!(
                lock_range >= stands_at - 1e-3,
                "'{}' stands {stands_at} out and locks at {lock_range}",
                object.base.id
            );
        }
    }

    /// `None` is the field's documented "give me the default". A signature the
    /// builder wrote is not a default.
    #[test]
    fn an_authored_signature_survives_the_derivation() {
        let mut objects = objects();
        let authored = Meters(7.0);
        let first = objects
            .iter_mut()
            .find(|object| matches!(object.kind, ScenarioObjectKind::Beacon(_)))
            .expect("the range ships beacons");
        let ScenarioObjectKind::Beacon(beacon) = &mut first.kind else {
            unreachable!("filtered on the kind");
        };
        beacon.lock_signature = Some(authored);
        let id = first.base.id.clone();

        sign_beacons(
            &mut objects,
            RANGE_ORIGIN,
            &[],
            &TargetingSettings::default(),
        );

        let signed = find(&objects, &id);
        let ScenarioObjectKind::Beacon(beacon) = &signed.kind else {
            unreachable!("it was a beacon going in");
        };
        assert_eq!(beacon.lock_signature, Some(authored));
    }
}
