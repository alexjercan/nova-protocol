//! The editor's document: a tree of NODES, and the context you are inside.
//!
//! Everything the editor edits is a node entity. A [`ScenarioNode`] holds
//! [`ShipNode`]s and [`ObjectNode`]s, a ship holds [`SectionNode`]s, and each
//! node carries its own config as a component - so "the ship being built" is not
//! a resource anywhere, it is a subtree. Two ships cost nothing but two
//! subtrees, and the rocks, beacons and lights standing around them are the
//! same kind of thing one level up.
//!
//! MODEL AND VIEW ARE SEPARATE ENTITIES. A node is data and persists across
//! [`ExampleStates`]; its [`NodeView`] child carries the mesh, the collider and
//! the picking, and is `DespawnOnExit(Editor)`. That split is what lets Play
//! leave the editor and come back to the same document, and it is why a node can
//! never carry a collider into the flown scenario: the thing with the collider
//! is the thing that gets despawned.
//!
//! Picking therefore lands on a VIEW. Every pointer path maps it back with
//! [`node_of_view`].

use avian3d::prelude::{Collider, ColliderAabb, Sensor};
use bevy::prelude::*;
use nova_assets::draft::prelude::AssetDraft;
use nova_events::units::prelude::*;
use nova_gameplay::prelude::{
    subtree_bounding_sphere, subtree_local_collider_aabb, Allegiance, AssetRef, ShipInventoryStock,
};
use nova_input::prelude::InputSource;
use nova_scenario::prelude::*;
use nova_ship::prelude::*;

use crate::{
    asset::session::unregister_project_sections,
    bundle::{insert_lifted_ship, lift_objects, FileDesigns, LiftSource},
    config::{EditorCamera, EditorSays, SelectedNode},
    event::lift,
    frame::CameraFraming,
    history::forget_history,
    preview::{insert_preview_object, PreviewArt},
    project::{verbs::open_project_document, ModProject},
    scenario::{DEFAULT_SCENARIO_DESCRIPTION, DEFAULT_SCENARIO_NAME, DEFAULT_SKY},
    template::ScenarioTemplate,
    ExampleStates,
};

/// How much clear space the stage keeps between two automatically laid out
/// ships, measured between their COLLIDER BOUNDS rather than their origins.
///
/// A fixed origin spacing is the bug this replaces: two carrier designs 24 u
/// apart interpenetrate on the stage and in the flown sandbox, because
/// `crate::bundle::lower_ship` hands the node transform straight to the spawn.
const SHIP_LAYOUT_GAP: Meters = Meters(20.0);

/// A minted ship the stage still lays out for the builder, and where the layout
/// last put it.
///
/// The remembered point is what tells an automatic move from a manual one: the
/// layout knows exactly what it wrote, so a translation that is not that value
/// came from the creator - the inspector's Position row, the gizmo, or a stage
/// drag - and the ship leaves the row for good. One rule rather than a hook in
/// each of the three gestures, which is what keeps a fourth from being missed.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct AutoLayout(pub(crate) Vec3);

/// The asset paths an object node's config points at.
///
/// DIRECT paths, not `self://` or `dep://`: the editor's document is built at
/// runtime outside the mod merge, so a scheme ref placed here would never be
/// rewritten and would resolve to nothing.
pub(crate) const ASTEROID_TEXTURE: &str = "base/textures/asteroid.png";
/// The sound a placed rock's destruction plays: the rock's own, not the
/// hull's. A placed asteroid carries `ImpactSurface::Rock` for its HIT voice
/// and must not borrow ship plate for the other half.
pub(crate) const DESTROY_SOUND: &str = "base/sounds/destroy_rock.wav";
/// The sound a hull built in the editor comes apart with. Every catalog ship
/// authors this one; a hull the builder made would otherwise die in silence
/// where the stock corvette speaks.
pub(crate) const SHIP_COLLAPSE_SOUND: &str = "base/sounds/destroy_ship.wav";
/// The cockpit's feedback voice, which every catalog ship authors and a hull
/// built here - drawn part by part or rolled by Generate - would otherwise fly
/// without: the radar cues, the alarms and the RCS hiss are the GAME's sounds,
/// not one hull's, so a builder's ship speaks with the same instruments as the
/// stock corvette.
pub(crate) const LOCK_ON_SOUND: &str = "base/sounds/lock_on.wav";
/// Lock cleared.
pub(crate) const LOCK_OFF_SOUND: &str = "base/sounds/lock_off.wav";
/// Radar hold denied - the hull has no LOCK capability.
pub(crate) const RADAR_DENY_SOUND: &str = "base/sounds/radar_deny.wav";
/// A held radar gesture re-designated to a new target.
pub(crate) const RADAR_RETARGET_SOUND: &str = "base/sounds/radar_retarget.wav";
/// Weapons safety re-engaged.
pub(crate) const SAFETY_ON_SOUND: &str = "base/sounds/safety_on.wav";
/// A hostile holds this ship in its combat lock.
pub(crate) const WARN_LOCK_SOUND: &str = "base/sounds/warn_lock.wav";
/// A magazine ran dry - the cockpit gauge, not the gun's own click.
pub(crate) const AMMO_DRY_SOUND: &str = "base/sounds/ammo_dry.wav";
/// The hull is critical.
pub(crate) const WARN_HULL_SOUND: &str = "base/sounds/warn_hull.wav";
/// The ship's torpedo got the kill.
pub(crate) const KILL_CONFIRM_SOUND: &str = "base/sounds/kill_confirm.wav";
/// The ship's torpedo is closing on its locked target.
pub(crate) const TORPEDO_CLOSING_SOUND: &str = "base/sounds/torpedo_closing.wav";
/// The RCS fine-adjust loop, sustained while the ship burns it.
pub(crate) const RCS_LOOP_SOUND: &str = "base/sounds/rcs_loop.wav";

/// Marker on every node of the document tree, at every depth.
#[derive(Component, Debug)]
pub(crate) struct EditorNode;

/// A node's stable id.
///
/// Minted once when the node is created and never re-derived, because it is what
/// a saved file and its input mapping are keyed by. Never the live entity id:
/// those do not survive a process restart, or even leaving the editor and
/// coming back.
///
/// Unique within the PARENT, which is exactly the scope both consumers need -
/// `input_mapping` keys are per hull, and `BaseScenarioObjectConfig::id` is per
/// scenario.
#[derive(Component, Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NodeId(pub(crate) String);

/// The next ordinal this node hands out to a child id.
///
/// Monotonic, never reused: deleting `thruster_2` and placing another thruster
/// mints `thruster_3`. Reuse would let a stale reference to the old id silently
/// attach to the new section.
#[derive(Component, Debug, Default)]
pub(crate) struct NextChildOrdinal(pub(crate) u32);

/// The outermost node: the scenario being edited. One per document, and the
/// context the editor opens in.
///
/// A node with FIELDS, like [`ShipNode`] and [`ObjectNode`]: everything the
/// document says at scenario level rather than about one thing standing in it.
/// It was a bare marker while the panel showed the root three read-only
/// counts, so every scenario-level value the editor wrote was a constant in
/// the lowering.
///
/// What is NOT here is what the BUILD TARGET decides rather than the builder:
/// the mod id (one save slot, `bundle::MOD_ID`) and the range's own id (the
/// Play sandbox lowers into the reserved sandbox id, a save into its slot's).
/// See [`crate::scenario::Range`].
#[derive(Component, Debug, Clone, Reflect)]
pub(crate) struct ScenarioNode {
    /// What the scenario is CALLED, in the Scenarios picker and the editor's
    /// own breadcrumb.
    pub(crate) name: String,
    /// The one-line description the picker's details pane reads.
    pub(crate) description: String,
    /// The cubemap the range comes up under, as a PATH: a save cannot write a
    /// resolved handle (see [`crate::scenario::range_scenario`]).
    pub(crate) cubemap: AssetRef<Image>,
    /// How bright that sky is, in lux. Two skies are not two exposures.
    pub(crate) skybox_brightness: f32,
    /// Cargo table for a generated world. An empty field disables generated loot.
    pub(crate) loot_table: String,
    #[reflect(ignore)]
    pub(crate) generated_world: bool,
}

impl Default for ScenarioNode {
    fn default() -> Self {
        Self {
            name: DEFAULT_SCENARIO_NAME.to_string(),
            description: DEFAULT_SCENARIO_DESCRIPTION.to_string(),
            cubemap: AssetRef::from(DEFAULT_SKY),
            skybox_brightness: DEFAULT_SKYBOX_BRIGHTNESS,
            loot_table: String::new(),
            generated_world: false,
        }
    }
}

/// Who drives a ship once the scenario runs.
///
/// A property of the SHIP, not of the edit context: "which ship do I fly" is
/// answered by the document, so entering a ship to work on it cannot change
/// which one Play hands to the player.
///
/// The same three states [`SpaceshipController`] has, because they answer the
/// same question. A hull with nobody at the controls is what every derelict in
/// a scenario is, and the editor could not say it until the seeded ones became
/// nodes of this kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ShipDriver {
    /// The ship the player flies on Play.
    #[default]
    Player,
    /// Driven by the AI once the scenario runs.
    Ai,
    /// Nobody drives it: it station-keeps, takes damage and comes apart.
    Adrift,
}

/// The side a ship of this kind stands on when nothing has chosen one.
///
/// AI ships stand NEUTRAL. A live pilot with no HOSTILE contact holds station,
/// so a ship added beside the player's neither opens fire off the line nor
/// gets shot by a woken picket - which is what "I put a second ship on the
/// range" means. The engine's own default for an AI ship is `Enemy`, and a
/// document that said nothing used to get that by accident.
///
/// A player ship and a derelict say nothing and take the engine's default:
/// `Allegiance::Player` for one, none at all for the other.
pub(crate) fn default_allegiance(driver: ShipDriver) -> Option<Allegiance> {
    match driver {
        ShipDriver::Ai => Some(Allegiance::Neutral),
        ShipDriver::Player | ShipDriver::Adrift => None,
    }
}

/// A ship being built: everything about it that is not one of its sections.
///
/// Also what a seeded hull is held as - a picket and a target hulk are ships
/// the document did not mint, and holding them as anything else meant a double
/// click could not go inside one. The three fields below the style are what a
/// spawn says about a hull that the hull itself does not: `driver`,
/// `allegiance` and `pilot` are exactly the parts of [`SpaceshipConfig`] that
/// are not its section list.
#[derive(Component, Debug, Clone)]
pub(crate) struct ShipNode {
    /// What the ship is CALLED: the name the tree, the breadcrumb and the
    /// flown scenario all read. Empty where nothing named it, and every
    /// surface falls back to the node's minted id.
    pub(crate) name: String,
    /// Show derived cladding in the editor viewport.
    pub(crate) skin: bool,
    /// The style id the skin wears, or `None` for the first style the
    /// content merge loaded.
    pub(crate) style: Option<String>,
    /// Who drives it once the scenario runs.
    pub(crate) driver: ShipDriver,
    /// Which side it fights for, or `None` to take the driver's own default -
    /// Player ships read `Allegiance::Player`, AI ships `Allegiance::Enemy`.
    /// `Some(Neutral)` is what makes a picket dormant.
    pub(crate) allegiance: Option<Allegiance>,
    /// The AI pilot's standing orders - patrol, orbit, leash, grace. Carried
    /// whole rather than picked apart because it is the scenario's own type and
    /// a picket's leash has to survive a trip through the document. Ignored
    /// unless `driver` is [`ShipDriver::Ai`].
    pub(crate) pilot: AIControllerConfig,
    /// Whether the range spawns this hull as a STATION rather than a ship: a
    /// parked, docked-with hull that a docked ship trades and refits at (see
    /// [`crate::station`]). Never set on the ship the player flies; the
    /// inspector refuses both ways round. An AI driver makes it a living
    /// station, no driver a dead one.
    pub(crate) station: bool,
    /// Whether the design is an object and not a ship: `ShipDesign::prop`.
    /// Never set on a flown hull or a station; the inspector refuses both.
    pub(crate) prop: bool,
}

impl Default for ShipNode {
    fn default() -> Self {
        Self {
            name: String::new(),
            skin: true,
            style: None,
            driver: ShipDriver::Player,
            allegiance: None,
            pilot: AIControllerConfig::default(),
            station: false,
            prop: false,
        }
    }
}

/// One section placed on a ship. Its POSE is the node's `Transform` rather than
/// a field, because the node is an entity and that is where an entity keeps its
/// pose.
#[derive(Component, Debug, Clone)]
pub(crate) struct SectionNode {
    /// Where the section's config comes from: inline, or a catalog prototype by
    /// id. The editor writes `Inline` today; `Prototype` resolves through
    /// [`SectionNode::resolve`] rather than being dropped, which is what the old
    /// rebuild path did to it.
    pub(crate) source: SectionSource,
    /// The inputs this section fires on. Document data rather than a component
    /// on the view: the view is render-only, and a binding that lived out there
    /// would be a second copy to keep in step across a despawn.
    pub(crate) binds: Vec<InputSource>,
}

impl SectionNode {
    /// The section's config, or `None` when a mod overlay dropped the prototype
    /// it names.
    pub(crate) fn resolve<'a>(
        &'a self,
        sections: Option<&'a GameSections>,
    ) -> Option<&'a SectionConfig> {
        self.source.resolve(sections)
    }

    /// The section as it is FLOWN: the config it resolves to with this
    /// placement's own patch applied.
    ///
    /// What every reader of a VALUE wants - the inspector's rows, the readout's
    /// stats - because a prototype reference that trims its engine's health
    /// says so in its patch and nowhere else. Readers of STRUCTURE (the kind,
    /// the collider, the link points, the art) take
    /// [`resolve`](Self::resolve) instead: a patch can move none of those, and
    /// they would pay a clone per frame for an answer that cannot change.
    ///
    /// Owned rather than borrowed, because a patched config is one nothing
    /// holds until it is asked for. `None` for the same reason `resolve` is:
    /// the prototype is not in the catalog. A patch the resolved section
    /// refuses - a kind that disagrees, a muzzle id that is not there - leaves
    /// the section at its prototype values rather than dropping it, and the
    /// content lint is where that is reported.
    pub(crate) fn patched(&self, sections: Option<&GameSections>) -> Option<SectionConfig> {
        let mut config = self.resolve(sections)?.clone();
        let _ = self.source.patch().apply(&mut config);
        Some(config)
    }

    /// The catalog id this section was built from - what the pipette arms and
    /// what a minted id is named after.
    pub(crate) fn prototype(&self) -> &str {
        self.source.prototype_id()
    }

    /// Whether this kind of section takes an input binding at all. Hull and
    /// controller sections do not.
    pub(crate) fn bindable(&self, sections: Option<&GameSections>) -> bool {
        self.resolve(sections).is_some_and(|config| {
            !matches!(
                config.kind,
                SectionKind::Hull(_) | SectionKind::Controller(_)
            )
        })
    }
}

/// One non-ship thing the world holds: a rock, a beacon, an anchor, a light -
/// or a fixed hull the editor does not design.
///
/// A sibling of the ships under the scenario node, because that is what it is:
/// one more object the range spawns on start. Its ID is the node's [`NodeId`]
/// and its POSE is the node's `Transform`, so the lowering reads both from
/// where a drag and a mint already wrote them, and the kind config carries only
/// what is left.
#[derive(Component, Debug, Clone)]
pub(crate) struct ObjectNode {
    /// The display name the spawned object wears.
    pub(crate) name: String,
    /// Which kind it is, and that kind's own config.
    pub(crate) kind: ScenarioObjectKind,
}

/// The object kinds the palette can place, in the order the rail lists them.
///
/// `Spaceship` is deliberately absent: a ship is added with Add Ship and built
/// out of sections, and the fixed hulls the default world stands on are seeded
/// rather than authored here.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObjectChoice {
    /// An invisible gravity/framing point.
    Anchor,
    /// A destructible rock.
    Asteroid,
    /// A nav waypoint with a HUD chip.
    Beacon,
    /// One of the scene's own lights.
    Light,
    /// A seeded world with a gravity well.
    Planet,
    /// A decorative non-physics field of GPU-batched small ice shards.
    IceField,
    /// Dust or gas that ships fly through and hide in.
    Cloud,
}

impl ObjectChoice {
    /// Every kind the palette offers.
    pub(crate) const ALL: [ObjectChoice; 7] = [
        ObjectChoice::Anchor,
        ObjectChoice::Asteroid,
        ObjectChoice::IceField,
        ObjectChoice::Cloud,
        ObjectChoice::Planet,
        ObjectChoice::Beacon,
        ObjectChoice::Light,
    ];

    /// The row label.
    pub(crate) fn label(self) -> &'static str {
        match self {
            ObjectChoice::Anchor => "Anchor",
            ObjectChoice::Asteroid => "Asteroid",
            ObjectChoice::IceField => "Ice Field",
            ObjectChoice::Cloud => "Cloud",
            ObjectChoice::Beacon => "Beacon",
            ObjectChoice::Light => "Light",
            ObjectChoice::Planet => "Planet",
        }
    }

    /// The stem a minted id is named after, so `asteroid_3` says what it is the
    /// same way `thruster_3` does.
    pub(crate) fn stem(self) -> &'static str {
        match self {
            ObjectChoice::Anchor => "anchor",
            ObjectChoice::Asteroid => "asteroid",
            ObjectChoice::IceField => "ice_field",
            ObjectChoice::Cloud => "cloud",
            ObjectChoice::Beacon => "beacon",
            ObjectChoice::Light => "light",
            ObjectChoice::Planet => "planet",
        }
    }

    /// A fresh object of this kind: the smallest config that reads as the thing
    /// it is. Every number here is a starting point the builder retunes, not a
    /// tuned value - a placed rock is a rock you can see, not the right rock.
    ///
    /// `None` for an asteroid when `rocks` is `None`: the base manifest names
    /// the stock rock's design, and a world without it has no stock rock.
    pub(crate) fn stock(self, rocks: Option<&RockDesigns>) -> Option<ObjectNode> {
        let kind = match self {
            // Inert: the well exists at zero strength, so a placed anchor frames
            // and anchors without pulling the player into something invisible.
            ObjectChoice::Anchor => ScenarioObjectKind::Anchor(AnchorConfig {
                body_radius: Meters(50.0),
                mass: None,
            }),
            ObjectChoice::Asteroid => ScenarioObjectKind::Asteroid(stock_rock(rocks?)),
            ObjectChoice::IceField => ScenarioObjectKind::IceField(IceFieldConfig::starter(7)),
            ObjectChoice::Cloud => ScenarioObjectKind::Cloud(CloudConfig {
                radius: Meters(400.0),
                cloud_type: CloudType::Dust,
                seed: 7,
                color: CloudColorType::Nearby,
            }),
            // Small, so a placed planet is a planet you can see, not a
            // backdrop that fills the frame the moment it lands. Every planet
            // is a well now, so the mass is authored here too, scaled to this
            // radius the same way the arena's own planetoid scales its mass
            // to its own (`ARENA_PLANETOID_MASS` at `ARENA_PLANETOID_RADIUS`
            // in `template.rs`) - a weak well at this size, not a silent zero.
            //
            // The seed is written out rather than left at zero, because the
            // template is what teaches the form: a planet names WHICH world of
            // its type it is, and there is no default for that.
            ObjectChoice::Planet => ScenarioObjectKind::Planet(PlanetConfig::new(
                PlanetType::DustWorld,
                Meters(120.0),
                7,
                8_000.0,
            )),
            ObjectChoice::Beacon => ScenarioObjectKind::Beacon(BeaconConfig {
                label: "BEACON".to_string(),
                radius: Meters(30.0),
                color: Color::srgb(0.20, 0.90, 1.0),
                area_radius: None,
                lock_signature: None,
            }),
            // Aimed by the NODE's rotation, not by `aim`: the pose lives on the
            // node like every other node's does, and a second aim point in the
            // config would be a copy to keep in step with it.
            ObjectChoice::Light => ScenarioObjectKind::Light(LightConfig::Directional {
                illuminance: 9_000.0,
                color: Color::WHITE,
                shadows: false,
                aim: None,
            }),
        };
        Some(ObjectNode {
            name: self.label().to_string(),
            kind,
        })
    }
}

/// The rock designs the shipped base manifest names, for tests.
#[cfg(test)]
pub(crate) fn test_rocks() -> RockDesigns {
    let manifest = nova_modding::prelude::parse_manifest(include_bytes!(
        "../../../assets/base/base.bundle.nova"
    ))
    .unwrap();
    let pairs = [
        ("base/rock", KIND_ROCK),
        ("base/metal", KIND_METAL),
        ("base/ice", KIND_ICE),
        ("base/carbon", KIND_CARBON),
    ];
    RockDesigns::checked(&manifest.rock_designs.unwrap(), |design| {
        pairs
            .iter()
            .find(|(id, _)| *id == design.as_str())
            .map(|(_, kind)| *kind)
    })
    .unwrap()
}

/// A stationary rock of the base manifest's stock design.
pub(crate) fn stock_rock(rocks: &RockDesigns) -> AsteroidConfig {
    let (design, kind) = rocks.stock();
    AsteroidConfig {
        design: design.clone(),
        radius: Meters(30.0),
        initial_velocity: MetersPerSecond3::ZERO,
        texture: AssetRef::from(ASTEROID_TEXTURE),
        kind: kind.clone(),
        destroy_sound: Some(AssetRef::from(DESTROY_SOUND)),
        seed: None,
        lock_signature: None,
    }
}

/// The render half of a node: mesh, collider and picking. Spawned on entering
/// the editor and despawned on leaving it, so the flown scenario never contains
/// one.
#[derive(Component, Debug)]
pub(crate) struct NodeView;

/// The node the editor is INSIDE, as a path from the scenario node down.
///
/// A path rather than one handle so exiting has somewhere to return to: enter
/// pushes, exit pops, and the root can never be popped. Empty until the document
/// exists.
#[derive(Resource, Debug, Default)]
pub(crate) struct EditContext {
    pub(crate) path: Vec<Entity>,
}

impl EditContext {
    /// The scenario node, or `None` before the document exists.
    pub(crate) fn scenario(&self) -> Option<Entity> {
        self.path.first().copied()
    }

    /// The node the editor is inside.
    pub(crate) fn current(&self) -> Option<Entity> {
        self.path.last().copied()
    }

    /// The ship being edited, or `None` out in the scenario context. Depth is
    /// the test because only a ship can be entered today.
    pub(crate) fn ship(&self) -> Option<Entity> {
        (self.path.len() >= 2).then(|| self.path[1])
    }

    /// Go inside `node`.
    ///
    /// A no-op before the document exists: there is nothing to be inside OF,
    /// and pushing onto an empty path would leave a ship node answering as the
    /// scenario node.
    pub(crate) fn enter(&mut self, node: Entity) {
        if self.path.is_empty() || self.current() == Some(node) {
            return;
        }
        // Entering a sibling is an enter, not a nest: drop back to the scenario
        // first so the path is always a real ancestry.
        self.path.truncate(1);
        self.path.push(node);
    }

    /// Come back out one level. The scenario node is the floor. Only a rig
    /// steps out by hand; the editor goes Back to another document instead.
    #[cfg(test)]
    pub(crate) fn exit(&mut self) {
        if self.path.len() > 1 {
            self.path.pop();
        }
    }

    /// Straight back to the scenario node, however deep the path is.
    pub(crate) fn exit_all(&mut self) {
        self.path.truncate(1);
    }
}

/// A minted id split into WHAT it is and WHICH one it is: `thruster_section_3`
/// is `("thruster", "3")` and `asteroid_7` is `("asteroid", "7")`. An id nobody
/// minted is all stem and no ordinal.
///
/// One rule, so the order a list is drawn in and the two columns a row is drawn
/// with agree about where an id ends and its number begins.
pub(crate) fn split_ordinal(id: &str) -> (&str, &str) {
    match id.split_once("_section_") {
        Some((stem, ordinal)) => (stem, ordinal),
        None => match id.rsplit_once('_') {
            Some((stem, tail))
                if !tail.is_empty() && tail.chars().all(|digit| digit.is_ascii_digit()) =>
            {
                (stem, tail)
            }
            _ => (id, ""),
        },
    }
}

/// The order minted ids take in a list: the stem, then the ordinal as a NUMBER.
///
/// Sorted as TEXT, `thruster_section_10` landed between `_1` and `_2`, so the
/// ordinal column - the only thing telling six reinforced hulls apart - read
/// `1, 10, 2`. The whole id breaks a tie, so the order is total.
pub(crate) fn id_order(id: &str) -> (&str, u64, &str) {
    let (stem, ordinal) = split_ordinal(id);
    // An ordinal too big for a `u64` sorts last rather than first: it is a
    // number nobody minted, and `unwrap_or_default` would file it under 0.
    (stem, ordinal.parse().unwrap_or(u64::MAX), id)
}

/// Every section node on `ship`, in id order.
///
/// SORTED rather than in query order: an archetype walk hands the same ship over
/// in whatever order its entities were spawned, and both the lowering (whose
/// output is a file) and the solver (whose refusals name section indices) need
/// one answer per ship. This is the sort `sync_editor_skin` used to do by
/// position, for the same reason and against a worse key.
pub(crate) fn sections_of<'a>(
    ship: Entity,
    nodes: &'a SectionNodes,
) -> Vec<(Entity, &'a NodeId, &'a SectionNode, &'a Transform)> {
    let mut found: Vec<_> = nodes
        .iter()
        .filter(|(_, child_of, ..)| child_of.parent() == ship)
        .map(|(entity, _, id, section, transform)| (entity, id, section, transform))
        .collect();
    found.sort_unstable_by(|a, b| id_order(&a.1 .0).cmp(&id_order(&b.1 .0)));
    found
}

/// Read-only access to every section node and its pose.
pub(crate) type SectionNodes<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ChildOf,
        &'static NodeId,
        &'static SectionNode,
        &'static Transform,
    ),
>;

/// Read-only access to every ship node.
pub(crate) type ShipNodes<'w, 's> =
    Query<'w, 's, (Entity, &'static ChildOf, &'static NodeId, &'static ShipNode)>;

/// Read-only access to every object node and its pose.
pub(crate) type ObjectNodes<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ChildOf,
        &'static NodeId,
        &'static ObjectNode,
        &'static Transform,
    ),
>;

/// Every object node of `scenario`, in id order.
///
/// SORTED for the same reason [`sections_of`] is: the output is a scenario's
/// object list, and a file that reordered itself on every save would diff
/// against itself.
pub(crate) fn objects_of<'a>(
    scenario: Entity,
    nodes: &'a ObjectNodes,
) -> Vec<(Entity, &'a NodeId, &'a ObjectNode, &'a Transform)> {
    let mut found: Vec<_> = nodes
        .iter()
        .filter(|(_, child_of, ..)| child_of.parent() == scenario)
        .map(|(entity, _, id, object, transform)| (entity, id, object, transform))
        .collect();
    found.sort_unstable_by(|a, b| id_order(&a.1 .0).cmp(&id_order(&b.1 .0)));
    found
}

/// One node the current edit context contains.
pub(crate) struct ContextNode<'a> {
    pub(crate) entity: Entity,
    pub(crate) id: &'a NodeId,
}

/// Everything the edit context CONTAINS, in id order.
///
/// At the scenario node that is its ships; inside a ship it is that ship's
/// sections. This lives here rather than in the rail that draws it because it
/// is a question about the document, and the probe has to answer it too - a
/// driven run that read the answer off the UI tree would be testing the rail
/// rather than the tree.
pub(crate) fn context_nodes<'a>(
    context: &EditContext,
    q_ships: &'a ShipNodes,
    q_objects: &'a ObjectNodes,
    nodes: &'a SectionNodes,
) -> Vec<ContextNode<'a>> {
    let Some(scenario) = context.scenario() else {
        return Vec::new();
    };
    let Some(ship) = context.ship() else {
        // Ships first, then the rest of the world - the order the tree draws
        // them in, because the ships are what a builder came here for and the
        // world is what stands around them.
        let mut ships: Vec<_> = q_ships
            .iter()
            .filter(|(_, owner, ..)| owner.parent() == scenario)
            .map(|(entity, _, id, _)| ContextNode { entity, id })
            .collect();
        ships.sort_unstable_by(|a, b| id_order(&a.id.0).cmp(&id_order(&b.id.0)));
        ships.extend(
            objects_of(scenario, q_objects)
                .into_iter()
                .map(|(entity, id, ..)| ContextNode { entity, id }),
        );
        return ships;
    };
    sections_of(ship, nodes)
        .into_iter()
        .map(|(entity, id, ..)| ContextNode { entity, id })
        .collect()
}

/// The id of the node the editor is inside, or `None` at the scenario node.
pub(crate) fn inside_id<'a>(context: &EditContext, q_ships: &'a ShipNodes) -> Option<&'a NodeId> {
    let ship = context.ship()?;
    q_ships.get(ship).ok().map(|(_, _, id, _)| id)
}

/// FOCUS the entered ship: inside one, every other ship AND the whole world
/// around it leaves the stage; at the scenario node everything is back.
///
/// The world goes with the sibling ships because focus means one thing: what
/// you are working on is what is on screen. Leaving the rocks up would also
/// take the founding click away - "nothing under the pointer" is how an empty
/// ship gets its first part, and a range full of scenery is never nothing.
///
/// Two writes because hiding is two facts. `Visibility` takes the meshes off
/// screen, and the views' `Pickable` follows it because the picking ray does
/// not care what renders - an invisible collider would still eat clicks.
pub(crate) fn sync_ship_focus(
    mut commands: Commands,
    context: Res<EditContext>,
    mut staged: Query<(Entity, &mut Visibility), Or<(With<ShipNode>, With<ObjectNode>)>>,
    q_sections: Query<&ChildOf, With<SectionNode>>,
    views: Query<(Entity, &ChildOf, Has<Pickable>), With<NodeView>>,
) {
    let entered = context.ship();
    let hidden = |node: Entity| entered.is_some_and(|edited| edited != node);
    for (node, mut visibility) in &mut staged {
        let wanted = if hidden(node) {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
    }
    // Views carry no `Pickable` of their own, so its presence IS the "this
    // node is off the stage" mark and removal restores the default. A section's
    // view answers for its SHIP; an object's view answers for itself.
    for (view, owner, ignored) in &views {
        let owner = owner.parent();
        let staged_node = q_sections
            .get(owner)
            .map_or(owner, |section_owner| section_owner.parent());
        match (hidden(staged_node), ignored) {
            (true, false) => {
                commands.entity(view).insert(Pickable::IGNORE);
            }
            (false, true) => {
                commands.entity(view).remove::<Pickable>();
            }
            _ => {}
        }
    }
}

/// The scenario root's pose as it stood before this frame's
/// [`sync_stage_frame`].
///
/// Collider bounds only move with the physics step, so on the frame the stage
/// turns they still stand in this pose.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub(crate) struct StageFrame {
    bounds_stood_in: Transform,
}

/// The pose that undoes `pose`. A node's pose carries no scale.
fn undone(pose: &Transform) -> Transform {
    let rotation = pose.rotation.inverse();
    Transform::from_translation(rotation * -pose.translation).with_rotation(rotation)
}

/// Stand the entered ship on the world origin, square to the axes.
///
/// A ship's pose only means something in the scenario, so the viewer shows it
/// at identity. The ship's `Transform` is document data and stays as it is: the
/// scenario root takes the inverse instead, which puts the hull, its sockets,
/// the picking and the camera in the ship's own frame. The root's pose is
/// nobody's data: no file holds it, and [`crate::history`] does not see it.
///
/// AFTER `reflow_auto_ships`, the other writer of a ship's pose.
pub(crate) fn sync_stage_frame(
    context: Res<EditContext>,
    mut poses: Query<&mut Transform, Without<EditorCamera>>,
    mut frame: ResMut<StageFrame>,
) {
    let Some(scenario) = context.scenario() else {
        return;
    };
    let wanted = context
        .ship()
        .and_then(|ship| poses.get(ship).ok())
        .map_or(Transform::IDENTITY, undone);
    let Ok(mut root) = poses.get_mut(scenario) else {
        return;
    };
    frame.bounds_stood_in = *root;
    if *root != wanted {
        *root = wanted;
    }
}

/// Snap the stage camera to the edit context: entering a ship frames that
/// ship, and the scenario node frames everything the document holds.
///
/// The frame comes from the context node's whole SUBTREE, the same bounds a
/// framing request uses. A ship framed on its transform alone put the camera 50
/// m up and 100 m back from wherever the hull was founded, so entering a 30-cell
/// carrier landed the eye inside plate; a scenario framed on ship translations
/// alone gave one carrier at the origin a spread of zero.
///
/// Keyed on the PATH (compared, not change-ticked: `exit()` at the floor marks
/// the resource changed without moving it) plus a fresh camera, because a
/// second editor visit spawns a new camera at the stock pose while the context
/// still points wherever it pointed.
pub(crate) fn sync_camera_focus(
    context: Res<EditContext>,
    mut framing: ResMut<CameraFraming>,
    fresh: Query<(), Added<EditorCamera>>,
    q_children: Query<&Children>,
    q_bounds: Query<&ColliderAabb, Without<Sensor>>,
    q_poses: Query<&Transform, Without<EditorCamera>>,
    camera: Option<Single<&mut Transform, With<EditorCamera>>>,
    frame: Res<StageFrame>,
    mut shown: Local<Option<Vec<Entity>>>,
    mut back: Option<ResMut<crate::project::trail::CameraReturn>>,
) {
    if fresh.is_empty() && shown.as_ref() == Some(&context.path) {
        return;
    }
    // The move is recorded only once it lands: an entered node or the camera
    // can be a frame away (both are spawned through commands), and a change
    // swallowed while they settle would leave the camera wherever it was.
    let Some(node) = context.current() else {
        return;
    };
    let Ok(pose) = q_poses.get(node) else {
        return;
    };
    let Some(camera) = camera else {
        return;
    };
    let stage = context
        .scenario()
        .and_then(|scenario| q_poses.get(scenario).ok())
        .copied()
        .unwrap_or_default();
    let mut transform = camera.into_inner();
    // Back puts the camera where the builder left that document.
    if let Some((pose, framed)) = back.as_mut().and_then(|back| back.0.take()) {
        *shown = Some(context.path.clone());
        *transform = pose;
        *framing = framed;
        return;
    }
    let (centre, spread) = subtree_bounding_sphere(node, &q_children, &q_bounds).map_or(
        (stage.transform_point(pose.translation), 0.0),
        |(centre, spread)| {
            let left = undone(&frame.bounds_stood_in).transform_point(centre);
            (stage.transform_point(left), spread)
        },
    );
    *shown = Some(context.path.clone());
    *transform = frame_stage(centre, spread);
    *framing = CameraFraming::on(centre, transform.translation);
}

/// Keep the automatically laid out ships in a +X row with
/// [`SHIP_LAYOUT_GAP`] of clear space between their collider bounds.
///
/// Run every frame rather than on a bounds change, because a hull's bounds
/// change for a dozen reasons - a section placed, a part swapped, a generated
/// hull arriving - and a row that reflowed for only some of them is a row that
/// is wrong for the rest. The work is one pass over the minted ships.
///
/// A ship is dropped from the row the moment anything else writes its
/// translation, which is what "until the creator positions one manually" means:
/// see [`AutoLayout`].
pub(crate) fn reflow_auto_ships(
    mut commands: Commands,
    mut ships: ParamSet<(
        Query<(Entity, &NodeId, &mut Transform, &mut AutoLayout), With<ShipNode>>,
        Query<&Transform>,
    )>,
    q_children: Query<&Children>,
    q_colliders: Query<&Collider, Without<Sensor>>,
) {
    // The ordinal alone orders the row: only a MINTED ship is ever laid out,
    // and every minted id carries the one stem.
    let mut laid: Vec<(u64, Entity)> = Vec::new();
    for (entity, id, pose, auto) in &ships.p0() {
        if pose.translation != auto.0 {
            commands.entity(entity).remove::<AutoLayout>();
            continue;
        }
        laid.push((id_order(&id.0).1, entity));
    }
    let q_transforms = ships.p1();
    let mut row: Vec<(u64, Entity, f32, f32)> = laid
        .into_iter()
        .map(|(ordinal, entity)| {
            let (left, right) =
                match subtree_local_collider_aabb(entity, &q_children, &q_transforms, &q_colliders)
                {
                    Some(bounds) => (bounds.min.x, bounds.max.x),
                    // A ship with no sections yet stands on its own origin. It
                    // takes no width, so the next hull sits one gap along.
                    None => (0.0, 0.0),
                };
            (ordinal, entity, left, right)
        })
        .collect();
    row.sort_unstable_by_key(|(ordinal, ..)| *ordinal);
    let gap = SHIP_LAYOUT_GAP.to_engine();
    // The first ship keeps the ORIGIN, wherever its bounds fall around it: the
    // stage's stock view is framed on it, and a row that slid its first hull
    // off centre as it grew would move the camera every time a part landed.
    let mut edge: Option<f32> = None;
    for (_, entity, left, right) in row {
        let x = edge.map_or(0.0, |edge| edge - left);
        edge = Some(x + right + gap);
        let mut q_ships = ships.p0();
        let Ok((_, _, mut pose, mut auto)) = q_ships.get_mut(entity) else {
            continue;
        };
        let put = Vec3::new(x, pose.translation.y, pose.translation.z);
        if pose.translation != put {
            pose.translation = put;
        }
        if auto.0 != put {
            auto.0 = put;
        }
    }
}

/// How much further back the frame stands than the spread alone asks for.
///
/// The docked panels take about half the window at the 1024-wide size the
/// editor is built for, so content framed to fill the WINDOW puts its outer
/// ships under the rail - visible, and unclickable, because the panel eats the
/// pick. Framing to the band between the panels is what this buys: at a spread
/// of 12 (two ships 24 apart) the outer hull lands a comfortable 45px inside
/// the rail edge rather than 7px outside it.
const CHROME_ROOM: f32 = 1.6;

/// The stock editor view over `target`: the spawn pose slid onto it, backed
/// off by `spread` (and the room the chrome takes) so a stage of several ships
/// fits BETWEEN the panels. Zero spread IS the spawn pose, which is what keeps
/// the driven walks' fixed screen points meaning what they measured.
pub(crate) fn frame_stage(target: Vec3, spread: f32) -> Transform {
    let spread = spread * CHROME_ROOM;
    Transform::from_translation(target + Vec3::new(0.0, 5.0 + 0.75 * spread, 10.0 + 1.5 * spread))
        .looking_at(target, Vec3::Y)
}

/// Delete the document on the way out of the session (Back to Main Menu).
///
/// The nodes survive every INNER state change on purpose - Play leaves and
/// returns to the same ships - but a session ends at the main menu, and a
/// document that outlived it read as the editor never resetting (owner,
/// 2026-08-25). Despawning the scenario node takes the whole tree with it;
/// the context and selection are cleared so nothing points into the rubble.
///
/// The PROJECT goes too. The next session opens through the hub, and a Ctrl+S
/// there must not write over the mod this one saved.
pub(crate) fn teardown_document(
    mut commands: Commands,
    mut context: ResMut<EditContext>,
    mut selected: ResMut<SelectedNode>,
    roots: Query<Entity, With<ScenarioNode>>,
) {
    for root in &roots {
        commands.entity(root).despawn();
    }
    if !context.path.is_empty() {
        context.path.clear();
    }
    if selected.primary().is_some() {
        selected.set(None);
    }
    commands.queue(unregister_project_sections);
    commands.remove_resource::<ModProject>();
    forget_history(&mut commands);
}

/// The node a picking hit belongs to: hits land on views, and the document is
/// the parent.
pub(crate) fn node_of_view(
    view: Entity,
    views: &Query<&ChildOf, With<NodeView>>,
) -> Option<Entity> {
    views.get(view).ok().map(ChildOf::parent)
}

/// Mint the next id under `parent`, named after `prototype`.
pub(crate) fn mint_id(
    ordinals: &mut Query<&mut NextChildOrdinal>,
    parent: Entity,
    prototype: &str,
) -> NodeId {
    let ordinal = match ordinals.get_mut(parent) {
        Ok(mut next) => {
            next.0 += 1;
            next.0
        }
        // A parent with no counter cannot mint a unique id, and a duplicate id
        // is a silently broken save. Loud and non-fatal.
        Err(_) => {
            error!("editor: node {parent} has no id counter - falling back to ordinal 0");
            0
        }
    };
    NodeId(format!("{prototype}_{ordinal}"))
}

/// Create the document if there is none, out of the open project.
///
/// Lazily rather than at plugin build so a headless rig that never opens the
/// editor never grows a tree. The document is NOT `DespawnOnExit` of any inner
/// state: Play and F1 round-trip it. It dies with the SESSION instead - Back
/// to Main Menu runs [`teardown_document`] (owner decision, 2026-08-25).
///
/// The player reaches the editor through the Mod Hub, which opens a project
/// first. With none open this is a walk or a rig that came in by
/// [`crate::EditorOpensScratch`] or stood the state up by hand, so it gets a mod
/// with no id, founded from the default template.
pub(crate) fn ensure_document(world: &mut World) {
    if world.resource::<EditContext>().scenario().is_some() {
        return;
    }
    if !world.contains_resource::<ModProject>() {
        let template = ScenarioTemplate::default();
        world.insert_resource(ModProject::new(None, "Scratch Mod", "", template));
    }
    open_project_document(world);
}

/// Found a document: one scenario node, seeded from `template`, and the context
/// standing on it.
///
/// A new document opens on a WORLD rather than on the void, and which world is
/// the builder's choice (see [`ScenarioTemplate`]). Seeded HERE, once, when the
/// document is created - a "the world looks empty, refill it" pass would
/// resurrect everything the builder deleted on the next editor entry.
pub(crate) fn found_document(
    commands: &mut Commands,
    sections: Option<&GameSections>,
    rocks: Option<&RockDesigns>,
    context: &mut EditContext,
    template: ScenarioTemplate,
) -> Entity {
    let scenario = found_empty_document(commands, context);
    commands.entity(scenario).insert(template.settings());
    // Through the SAME lift a saved file goes through: the stock range's hulks
    // and pickets are hulls with sections, and a hull the document held as an
    // opaque object was one a double click could not go inside.
    let seed = lift_objects(
        template.objects(sections),
        &FileDesigns::default(),
        LiftSource::Seed,
    );
    for object in seed.objects {
        insert_object_node(commands, scenario, object);
    }
    for ship in seed.ships {
        let (node, ordinal) = insert_lifted_ship(commands, sections, scenario, ship);
        commands.entity(node).insert(NextChildOrdinal(ordinal));
    }
    // The script is seeded the same way the world is, and for the same reason:
    // a template that stands a range up is one that WORKS - a briefing, an
    // objective, pickets that wake and a death that offers a retry - rather
    // than a world nothing ever reacts to.
    lift(commands, scenario, template.script(rocks));
    scenario
}

/// Found a document with NOTHING in it, entered.
///
/// The seed is what [`found_document`] adds on top. A LOAD founds an empty one
/// and fills it from the file: seeding the stock range first would leave every
/// rock the builder deleted standing beside the ones they saved.
pub(crate) fn found_empty_document(commands: &mut Commands, context: &mut EditContext) -> Entity {
    let scenario = commands
        .spawn((
            EditorNode,
            ScenarioNode::default(),
            NodeId("scenario".to_string()),
            NextChildOrdinal::default(),
            Name::new("Scenario Node"),
            Transform::default(),
            Visibility::Visible,
        ))
        .id();
    context.path = vec![scenario];
    scenario
}

/// Put one authored scenario object into the document under `scenario`, keeping
/// the id, name and pose the config carries.
///
/// The id is taken as WRITTEN rather than minted: the default world's objects
/// are named by the sandbox's own events (`picket_warden` is what the wake
/// handler flips, `beacon_veil` is what swaps the sky), so a re-minted id would
/// leave the script pointing at nothing.
pub(crate) fn insert_object_node(
    commands: &mut Commands,
    scenario: Entity,
    config: ScenarioObjectConfig,
) -> Entity {
    let id = NodeId(config.base.id);
    // Engine boundary: a node's pose is a Bevy transform, which counts world
    // units, and the config it was lifted from counts meters.
    let transform = Transform::from_translation(config.base.position.to_engine())
        .with_rotation(config.base.rotation);
    insert_object(
        commands,
        scenario,
        id,
        ObjectNode {
            name: config.base.name,
            kind: config.kind,
        },
        transform,
    )
}

/// Add `stock`, a fresh object of `choice`, to the world at `transform`,
/// under a minted id.
pub(crate) fn spawn_object_node(
    commands: &mut Commands,
    ordinals: &mut Query<&mut NextChildOrdinal>,
    scenario: Entity,
    choice: ObjectChoice,
    stock: ObjectNode,
    transform: Transform,
) -> Entity {
    let id = mint_id(ordinals, scenario, choice.stem());
    // Named for the id it was minted under, so two rocks are two names in the
    // tree rather than two rows both reading "Asteroid".
    let object = ObjectNode {
        name: minted_name(&id.0),
        ..stock
    };
    insert_object(commands, scenario, id, object, transform)
}

/// Place ship design `design` under `scenario` by reference: the spawn names
/// the design, so an edit to the design reaches every placement of it. The
/// node id is the design's short name and an ordinal.
pub(crate) fn spawn_design_node(
    commands: &mut Commands,
    ordinals: &mut Query<&mut NextChildOrdinal>,
    scenario: Entity,
    design: &ShipDesignPrototype,
    transform: Transform,
) -> Entity {
    let full = design.id.as_str();
    let local = full.rsplit('/').next().unwrap_or(full);
    let stem = local.rsplit("__").next().unwrap_or(local);
    let id = mint_id(ordinals, scenario, stem);
    let object = ObjectNode {
        name: design.name.clone(),
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            design: ShipDesignSource::Prototype {
                id: design.id.clone(),
                section_patches: default(),
            },
            inventory: ShipInventoryStock::new([]),
            ..default()
        }),
    };
    insert_object(commands, scenario, id, object, transform)
}

/// The spawn itself, for callers that already know the id.
///
/// No view: an object's body is a mesh the editor BUILDS, which needs asset
/// stores a `Commands`-only path cannot reach, so [`sync_object_views`] gives it
/// one. That also covers the two other ways an object node appears - the
/// document seed, and a second visit to the editor after its views were
/// despawned.
fn insert_object(
    commands: &mut Commands,
    scenario: Entity,
    id: NodeId,
    object: ObjectNode,
    transform: Transform,
) -> Entity {
    commands
        .spawn((
            EditorNode,
            Name::new(format!("Object Node {}", id.0)),
            id,
            object,
            transform,
            // INHERITED for the same reason a section is: an explicit `Visible`
            // overrides the hidden ancestor `sync_ship_focus` is relying on.
            Visibility::Inherited,
            ChildOf(scenario),
        ))
        .id()
}

/// Give every object node a view, and only one.
///
/// A reconciler rather than an eager spawn beside the node, unlike a section:
/// three different things create object nodes (the document seed, the palette,
/// and a second editor visit that found the nodes without bodies), and all
/// three would otherwise have to carry the asset stores the mesh is built from.
pub(crate) fn sync_object_views(
    mut commands: Commands,
    mut art: PreviewArt,
    sections: Option<Res<GameSections>>,
    ships: Option<Res<GameShipDesigns>>,
    stations: Option<Res<GameStationDesigns>>,
    project: Option<Res<ModProject>>,
    nodes: Query<(Entity, &NodeId, &ObjectNode, Option<&Children>)>,
    views: Query<(), With<NodeView>>,
) {
    // Built at the first bare node: most frames have none.
    let mut designs = None;
    for (node, id, object, children) in &nodes {
        let bodied =
            children.is_some_and(|children| children.iter().any(|child| views.contains(child)));
        if bodied {
            continue;
        }
        let (ships, stations) = designs.get_or_insert_with(|| {
            drawn_designs(ships.as_deref(), stations.as_deref(), project.as_deref())
        });
        commands.entity(node).with_children(|parent| {
            let mut view = parent.spawn((
                DespawnOnExit(ExampleStates::Editor),
                NodeView,
                Name::new("Object View"),
                Transform::default(),
                Visibility::Inherited,
            ));
            insert_preview_object(
                &mut view,
                &id.0,
                object,
                &mut art,
                sections.as_deref(),
                ships,
                stations,
            );
        });
    }
}

/// The designs a spawn may name on the stage: the game's, and the open mod's,
/// which no catalog holds until the mod is saved and enabled.
fn drawn_designs(
    ships: Option<&GameShipDesigns>,
    stations: Option<&GameStationDesigns>,
    project: Option<&ModProject>,
) -> (GameShipDesigns, GameStationDesigns) {
    let mut ships = ships.cloned().unwrap_or_default();
    let stations = stations.cloned().unwrap_or_default();
    for item in project.iter().flat_map(|project| project.data.items()) {
        if let AssetDraft::Ship(design) = item {
            ships.0.insert(0, design.clone());
        }
    }
    (ships, stations)
}

/// An object's CONFIG took an edit, so the body built from it is stale.
///
/// Announced by the writer rather than read off `Changed<ObjectNode>`, because
/// the node is marked for its name and its pose as well, and a REFUSED edit
/// marked it for nothing at all. A rebuild is a fresh mesh, a fresh material
/// and a fresh collider, and a held scrub asks once a frame.
#[derive(Message)]
pub(crate) struct ObjectBodyStale(pub(crate) Entity);

/// Take the body off an object whose config just changed, so the pair above
/// builds it again from what the config now says.
///
/// A node's view is built ONCE - by [`sync_object_views`] when the node has
/// none, or by [`rebuild_node_views`] on the way into the editor - because
/// until the inspector existed nothing could change a config that already had
/// a body. Dropping the body is the whole mechanism: a rock typed from radius
/// 3 to radius 12 has to be a bigger rock on the stage, not a bigger rock the
/// next time you visit.
///
/// SECTIONS are deliberately not here. What an editable section field changes
/// (thrust, health) is not what its mesh is built from, and rebuilding a
/// section view would drop the skin derivation and the placement solve
/// that read it in the same frame.
pub(crate) fn drop_edited_views(
    mut commands: Commands,
    mut stale: MessageReader<ObjectBodyStale>,
    nodes: Query<&Children>,
    views: Query<(), With<NodeView>>,
) {
    for ObjectBodyStale(node) in stale.read() {
        let Ok(children) = nodes.get(*node) else {
            continue;
        };
        for view in children.iter().filter(|child| views.contains(*child)) {
            commands.entity(view).despawn();
        }
    }
}

/// The stem every id the editor MINTS for a ship carries.
///
/// What tells a ship the builder added from one the range came with: a seeded
/// hull keeps the scenario's own id (`picket_warden`, `hulk_0`), because that
/// is what the wake handler flips.
pub(crate) const MINTED_SHIP_STEM: &str = "ship";

/// Add an EMPTY ship to the document, and say which node it is.
///
/// Additive: a second "Add Ship" is one more subtree standing beside the first
/// rather than a reset. The new ship joins the automatic +X row
/// ([`reflow_auto_ships`]) so two of them are two things on the stage rather
/// than one pile, however big either hull grows.
///
/// Entering the new ship is the CALLER's decision, because the two verbs that
/// mint one disagree about it: a blank ship must be entered - which part it
/// starts from is the builder's first decision, made by the founding click
/// (see `crate::placement::found_empty_ship`) - and a generated one must not,
/// since it arrives finished and the block that generated it is the scenario's.
pub(crate) fn spawn_ship_node(
    commands: &mut Commands,
    ordinals: &mut Query<&mut NextChildOrdinal>,
    context: &EditContext,
    driver: ShipDriver,
) -> Option<Entity> {
    let scenario = context.scenario()?;
    let id = mint_id(ordinals, scenario, MINTED_SHIP_STEM);
    let ship = commands
        .spawn((
            EditorNode,
            ShipNode {
                name: minted_name(&id.0),
                driver,
                allegiance: default_allegiance(driver),
                ..default()
            },
            Name::new(format!("Ship Node {}", id.0)),
            id,
            NextChildOrdinal::default(),
            Transform::default(),
            AutoLayout(Vec3::ZERO),
            Visibility::Visible,
            ChildOf(scenario),
        ))
        .id();
    Some(ship)
}

/// A minted id, said the way a person would: `ship_1` reads "Ship 1".
///
/// A name a builder can then change. The id it came from does not change with
/// it - the id is what the document, the walks and the save file key on, and a
/// rename that moved it would break every one of them.
pub(crate) fn minted_name(id: &str) -> String {
    id.split('_')
        .map(|word| {
            let mut letters = word.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Put a ship the document already named back under `scenario` - the load's
/// counterpart to [`spawn_ship_node`], which mints.
///
/// The context is NOT entered: a load lands you at the scenario node looking at
/// what you opened, not inside whichever ship the file listed last.
pub(crate) fn insert_ship_node(
    commands: &mut Commands,
    scenario: Entity,
    id: NodeId,
    ship: ShipNode,
    transform: Transform,
) -> Entity {
    commands
        .spawn((
            EditorNode,
            Name::new(format!("Ship Node {}", id.0)),
            ship,
            id,
            NextChildOrdinal::default(),
            transform,
            Visibility::Visible,
            ChildOf(scenario),
        ))
        .id()
}

/// Put a section back on `ship` with the source the file wrote, and give it a
/// view if its config can be resolved.
///
/// Unlike [`spawn_section_node`] this does not inline what it is handed: a
/// saved section may name a catalog prototype, and re-inlining it would fork
/// the design away from the catalog it was built against. A prototype the
/// catalog has lost keeps its place in the document with nothing to show, which
/// is what [`rebuild_node_views`] warns about.
pub(crate) fn insert_lifted_section(
    commands: &mut Commands,
    sections: Option<&GameSections>,
    ship: Entity,
    id: NodeId,
    section: SectionNode,
    transform: Transform,
) -> Entity {
    let config = section.resolve(sections).cloned();
    let node = commands
        .spawn((
            EditorNode,
            Name::new(format!("Section Node {}", id.0)),
            section,
            id,
            transform,
            Visibility::Inherited,
            ChildOf(ship),
        ))
        .id();
    if let Some(config) = config {
        spawn_node_view(commands, node, &config);
    }
    node
}

/// Set a node's id counter to `ordinal`, so the next mint under it is fresh.
///
/// The load's last step on every node it filled: the counter is what stops a
/// newly placed part from taking an id the file already used.
pub(crate) fn resume_ordinals(
    ordinals: &mut Query<&mut NextChildOrdinal>,
    node: Entity,
    ordinal: u32,
) {
    if let Ok(mut next) = ordinals.get_mut(node) {
        next.0 = ordinal;
    }
}

/// Add a section to `ship` at `transform`, and give it a view to be seen by.
///
/// `config` is a CATALOG part, resolved by the caller from the id the gallery
/// armed - so the node NAMES it rather than copying it, and everything the
/// builder tunes on it afterwards is a patch over the part
/// (`inspect::edit_section`). A copy would be a part that stopped following the
/// one it was built from the moment it was placed.
pub(crate) fn spawn_section_node(
    commands: &mut Commands,
    ordinals: &mut Query<&mut NextChildOrdinal>,
    ship: Entity,
    config: &SectionConfig,
    transform: Transform,
    binds: Vec<InputSource>,
) -> Entity {
    // `/` is reserved for severed section IDs. The ordinal belongs to the
    // ship, so prototypes with the same local name still get distinct IDs.
    let prototype = config.base.id.as_str();
    let stem = prototype
        .rsplit_once('/')
        .map_or(prototype, |(_, tail)| tail);
    let id = mint_id(ordinals, ship, stem);
    insert_section_node(commands, ship, id, config, transform, binds)
}

/// The spawn itself, for callers that already know the id.
fn insert_section_node(
    commands: &mut Commands,
    ship: Entity,
    id: NodeId,
    config: &SectionConfig,
    transform: Transform,
    binds: Vec<InputSource>,
) -> Entity {
    let node = commands
        .spawn((
            EditorNode,
            SectionNode {
                source: SectionSource::Prototype {
                    id: config.base.id.clone(),
                    patch: SectionConfigPatch::EMPTY,
                },
                binds,
            },
            Name::new(format!("Section Node {}", id.0)),
            id,
            transform,
            // INHERITED, never `Visible`: an explicit `Visible` overrides a
            // hidden ancestor, so every section of a ship `sync_ship_focus`
            // hid would stay on screen while its picking was off.
            Visibility::Inherited,
            ChildOf(ship),
        ))
        .id();
    spawn_node_view(commands, node, config);
    node
}

/// Give `node` the mesh, collider and picking that make it visible and clickable.
pub(crate) fn spawn_node_view(commands: &mut Commands, node: Entity, config: &SectionConfig) {
    commands.entity(node).with_children(|parent| {
        let mut view = parent.spawn((
            DespawnOnExit(ExampleStates::Editor),
            NodeView,
            Transform::default(),
            Visibility::Inherited,
        ));
        insert_preview_section(&mut view, config, PreviewRole::Section);
    });
}

/// Rebuild every node's view on entering the editor.
///
/// The views are `DespawnOnExit(Editor)` and the nodes are not, so a second
/// visit finds a document with no bodies and gives it new ones. This replaces
/// the old re-keying rebuild, which had to re-derive both maps onto whatever
/// entities it happened to spawn - and which DROPPED any section it could not
/// inline.
pub(crate) fn rebuild_node_views(
    mut commands: Commands,
    sections: Option<Res<GameSections>>,
    nodes: Query<(Entity, &NodeId, &SectionNode, Option<&Children>)>,
    views: Query<(), With<NodeView>>,
) {
    for (node, id, section, children) in &nodes {
        // A section founded THIS frame already has its body: `ensure_document`
        // runs chained before this, and a second view would be a second mesh
        // on the same node.
        let bodied =
            children.is_some_and(|children| children.iter().any(|child| views.contains(child)));
        if bodied {
            continue;
        }
        let Some(config) = section.resolve(sections.as_deref()) else {
            warn!(
                "editor: section '{}' names prototype '{}', which is not in the catalog - \
                 it stays in the document but has nothing to show",
                id.0,
                section.prototype()
            );
            continue;
        };
        spawn_node_view(&mut commands, node, config);
    }
}

/// True on a frame that could have made or cleared an id clash: an id was
/// written, a node changed parents, or a node with an id went away.
///
/// The removals are drained FIRST and into a `bool`, so `||` short-circuiting
/// cannot leave a frame's removals queued for the next one to re-read.
pub(crate) fn ids_or_parents_moved(
    ids: Query<(), Changed<NodeId>>,
    trees: Query<(), Changed<Children>>,
    mut gone: RemovedComponents<NodeId>,
) -> bool {
    let gone = gone.read().count() > 0;
    gone || !ids.is_empty() || !trees.is_empty()
}

/// Say when two children of one node ended up wearing the same id.
///
/// An id is the document's own key: it is what a save writes, what a load reads
/// back, and what the tree shows. Two rows with identical text are two rows
/// nothing can tell apart, and an `error!` line at the moment a counter goes
/// missing says nothing about the row that came out of it. Said once per clash,
/// and cleared when the clash goes.
///
/// GATED on [`ids_or_parents_moved`]: the scan is quadratic in the children of
/// one node, and a generated hull is one node with every section under it. The
/// `said` latch is a `Local`, so a frame this does not run leaves the last
/// verdict standing - which is the same verdict, because nothing moved.
pub(crate) fn report_duplicate_ids(
    parents: Query<&Children>,
    ids: Query<&NodeId>,
    mut said: Local<Option<String>>,
    mut says: EditorSays,
) {
    let clash = parents.iter().find_map(|children| {
        let mut seen: Vec<&str> = Vec::new();
        children.iter().find_map(|child| {
            let id = ids.get(child).ok()?;
            if seen.contains(&id.0.as_str()) {
                return Some(id.0.clone());
            }
            seen.push(&id.0);
            None
        })
    });
    if clash == *said {
        return;
    }
    if let Some(id) = &clash {
        says.flag(format!("two nodes are both called '{id}' - rename one"));
    }
    *said = clash;
}

#[cfg(test)]
mod tests {
    use avian3d::prelude::{Collider, SimpleCollider};
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::{
        config::EditorStatus, scenario::default_world_objects, template::ScenarioTemplate,
    };

    /// No catalog holds a mod's designs until it is saved and enabled, and a
    /// spawn that stands as authored still has to show its hull.
    #[test]
    fn a_kept_hull_draws_from_the_open_mods_designs() {
        let mut project = ModProject::new(None, "Red Run", "tester", ScenarioTemplate::Range);
        let id = ShipDesignId::from("red_run__hauler");
        let design = ShipDesignPrototype {
            id: id.clone(),
            name: "Hauler".to_string(),
            design: ShipDesign::default(),
        };
        project.edit().files.push(crate::project::ContentFile {
            path: "ships.content.nova".to_string(),
            items: vec![std::sync::Arc::new(AssetDraft::Ship(design))],
            kept: Default::default(),
        });

        let (ships, _) = drawn_designs(None, None, Some(&project));

        assert!(ships.get_design(&id).is_some());
    }

    /// The half-extent a test ship's collider box carries about its own origin.
    ///
    /// Kept on the view so [`settle_bounds`] can put the world box back where
    /// the node now stands - which is what the physics step does between
    /// frames, and what the stage framing reads.
    #[derive(Component, Clone, Copy)]
    struct TestHalf(Vec3);

    /// A document with nothing in it, and the context standing on it.
    fn empty_document() -> App {
        let mut app = App::new();
        app.init_resource::<EditContext>();
        app.init_resource::<CameraFraming>();
        app.init_resource::<StageFrame>();
        app.world_mut()
            .run_system_once(found_empty_document_here)
            .expect("the document is founded");
        app
    }

    /// [`found_empty_document`] as a system, so a test can raise one.
    fn found_empty_document_here(mut commands: Commands, mut context: ResMut<EditContext>) {
        found_empty_document(&mut commands, &mut context);
    }

    /// A minted ship node with one view under it, carrying a collider box of
    /// `half` about the ship's own origin.
    fn auto_ship(app: &mut App, ordinal: usize, half: Vec3) -> Entity {
        let scenario = app
            .world()
            .resource::<EditContext>()
            .scenario()
            .expect("a document");
        let ship = app
            .world_mut()
            .spawn((
                EditorNode,
                ShipNode::default(),
                NodeId(format!("{MINTED_SHIP_STEM}_{ordinal}")),
                Transform::default(),
                AutoLayout(Vec3::ZERO),
                ChildOf(scenario),
            ))
            .id();
        app.world_mut().spawn((
            NodeView,
            ChildOf(ship),
            Transform::default(),
            TestHalf(half),
            Collider::cuboid(half.x * 2.0, half.y * 2.0, half.z * 2.0),
            Collider::cuboid(half.x * 2.0, half.y * 2.0, half.z * 2.0).aabb(
                Vec3::ZERO,
                Quat::IDENTITY,
                0.0,
            ),
        ));
        ship
    }

    /// Put every test collider box back around the node that owns it - the
    /// step avian takes between two frames.
    fn settle_bounds(app: &mut App) {
        app.world_mut()
            .run_system_once(
                |mut views: Query<(&ChildOf, &TestHalf, &mut ColliderAabb)>,
                 ships: Query<&Transform>| {
                    for (owner, half, mut bounds) in &mut views {
                        let at = ships
                            .get(owner.parent())
                            .map_or(Vec3::ZERO, |pose| pose.translation);
                        *bounds = Collider::cuboid(half.0.x * 2.0, half.0.y * 2.0, half.0.z * 2.0)
                            .aabb(at, Quat::IDENTITY, 0.0);
                    }
                },
            )
            .expect("the bounds settle");
    }

    fn reflow(app: &mut App) {
        app.world_mut()
            .run_system_once(reflow_auto_ships)
            .expect("the row is laid out");
    }

    fn x_of(app: &App, ship: Entity) -> f32 {
        app.world()
            .entity(ship)
            .get::<Transform>()
            .expect("a pose")
            .translation
            .x
    }

    /// Two carriers minted one after the other must not share plate - on the
    /// stage OR in the flown sandbox, since the node transform is what the
    /// spawn is handed. A fixed 24 u between origins put a 30-cell hull inside
    /// its neighbour.
    #[test]
    fn two_automatic_carriers_stand_clear_of_each_other() {
        let mut app = empty_document();
        let first = auto_ship(&mut app, 1, Vec3::new(15.0, 4.0, 30.0));
        let second = auto_ship(&mut app, 2, Vec3::new(12.0, 4.0, 24.0));
        reflow(&mut app);

        assert_eq!(x_of(&app, first), 0.0, "the first hull keeps the origin");
        let clear = (x_of(&app, second) - 12.0) - (x_of(&app, first) + 15.0);
        assert!(
            (clear - SHIP_LAYOUT_GAP.to_engine()).abs() < 1e-3,
            "20 m of clear space between the two boxes, not {clear} u"
        );
    }

    /// The row FOLLOWS the hulls: a ship that grows pushes its neighbour along
    /// rather than growing into it.
    #[test]
    fn the_row_reflows_as_a_hull_grows() {
        let mut app = empty_document();
        auto_ship(&mut app, 1, Vec3::new(2.0, 2.0, 2.0));
        let second = auto_ship(&mut app, 2, Vec3::new(2.0, 2.0, 2.0));
        reflow(&mut app);
        let near = x_of(&app, second);

        *app.world_mut()
            .query::<&mut Collider>()
            .iter_mut(app.world_mut())
            .next()
            .expect("the first hull") = Collider::cuboid(80.0, 8.0, 80.0);
        reflow(&mut app);

        assert!(
            x_of(&app, second) > near + 30.0,
            "the neighbour stood off the bigger hull (was {near}, now {})",
            x_of(&app, second)
        );
    }

    /// Positioning a ship BY HAND takes it out of the row for good. The row is
    /// a convenience for hulls nobody has placed yet, not a rule about where a
    /// ship may stand.
    #[test]
    fn moving_a_ship_by_hand_takes_it_out_of_the_row() {
        let mut app = empty_document();
        auto_ship(&mut app, 1, Vec3::new(2.0, 2.0, 2.0));
        let second = auto_ship(&mut app, 2, Vec3::new(2.0, 2.0, 2.0));
        reflow(&mut app);

        let put = Vec3::new(-300.0, 12.0, 45.0);
        app.world_mut()
            .entity_mut(second)
            .get_mut::<Transform>()
            .expect("a pose")
            .translation = put;
        reflow(&mut app);

        assert!(
            app.world().entity(second).get::<AutoLayout>().is_none(),
            "a hand-placed ship is nobody's to move"
        );
        assert_eq!(
            app.world()
                .entity(second)
                .get::<Transform>()
                .expect("a pose")
                .translation,
            put,
            "and it stays exactly where it was put"
        );
    }

    /// Frames outrun physics steps, so the row must hold still across frames
    /// with no step between them. Reading avian's step-old bounds against the
    /// frame's pose fed each reflow's move into the next one, and the second
    /// hull walked off to infinity until avian panicked on its bounds.
    #[test]
    fn the_row_holds_still_across_frames_without_a_physics_step() {
        let mut app = empty_document();
        auto_ship(&mut app, 1, Vec3::new(2.0, 2.0, 2.0));
        let second = auto_ship(&mut app, 2, Vec3::new(2.0, 2.0, 2.0));

        app.world_mut()
            .run_system_once(reflow_auto_ships)
            .expect("the row is laid out");
        let laid = x_of(&app, second);
        app.world_mut()
            .run_system_once(reflow_auto_ships)
            .expect("the row is laid out again");

        assert_eq!(
            x_of(&app, second),
            laid,
            "a second reflow with no physics step between moved the hull"
        );
    }

    /// Entering a carrier has to put the camera OUTSIDE it. Framing a ship on
    /// its transform alone stood 50 m up and 100 m back from wherever the hull
    /// was founded, which is inside plate on a 30-cell hull.
    #[test]
    fn entering_a_carrier_frames_it_from_outside_its_own_bounds() {
        let mut app = empty_document();
        let half = Vec3::new(15.0, 6.0, 40.0);
        let carrier = auto_ship(&mut app, 1, half);
        settle_bounds(&mut app);
        let eye = app
            .world_mut()
            .spawn((EditorCamera, Transform::default()))
            .id();
        let scenario = app
            .world()
            .resource::<EditContext>()
            .scenario()
            .expect("a document");
        app.world_mut().resource_mut::<EditContext>().path = vec![scenario, carrier];

        app.world_mut()
            .run_system_once(sync_camera_focus)
            .expect("the context is framed");

        let at = app
            .world()
            .entity(eye)
            .get::<Transform>()
            .expect("a pose")
            .translation;
        assert!(
            at.x.abs() > half.x || at.y.abs() > half.y || at.z.abs() > half.z,
            "the camera landed inside the hull at {at:?}"
        );
    }

    /// At the SCENARIO context the frame is the whole document, hull size and
    /// all - not the spread of the ship translations, which is zero when one
    /// carrier sits on the origin.
    #[test]
    fn the_scenario_context_frames_the_whole_document() {
        let mut app = empty_document();
        let half = Vec3::new(15.0, 6.0, 40.0);
        auto_ship(&mut app, 1, half);
        settle_bounds(&mut app);
        let eye = app
            .world_mut()
            .spawn((EditorCamera, Transform::default()))
            .id();

        app.world_mut()
            .run_system_once(sync_camera_focus)
            .expect("the context is framed");

        let at = app
            .world()
            .entity(eye)
            .get::<Transform>()
            .expect("a pose")
            .translation;
        assert!(
            at.length() > frame_stage(Vec3::ZERO, 0.0).translation.length() * 2.0,
            "one carrier at the origin is not a spread of zero (got {at:?})"
        );
        let framing = *app.world().resource::<CameraFraming>();
        assert!(
            framing.distance > Meters::from_engine(half.length()),
            "and the reach recorded holds the whole document (got {:?})",
            framing.distance
        );
    }

    /// The gate in front of `report_duplicate_ids` has to fire on every way a
    /// clash can appear OR go. One it misses leaves the rail silent about a
    /// real clash, because the latch is still holding the last verdict.
    ///
    /// The middle step takes the id off WITHOUT despawning the node, which is
    /// the case only `RemovedComponents` sees: the entity is still a child, so
    /// the parent's `Children` never changes.
    #[test]
    fn the_duplicate_gate_fires_on_a_clash_appearing_and_on_one_going() {
        let mut app = App::new();
        app.init_resource::<Time>();
        app.init_resource::<EditorStatus>();
        app.add_systems(Update, report_duplicate_ids.run_if(ids_or_parents_moved));

        let parent = app.world_mut().spawn_empty().id();
        app.world_mut()
            .spawn((NodeId("hull_1".to_string()), ChildOf(parent)));
        let second = app
            .world_mut()
            .spawn((NodeId("hull_2".to_string()), ChildOf(parent)))
            .id();
        app.update();
        assert_eq!(said(&app), None, "two ids that differ are not a clash");

        app.world_mut()
            .entity_mut(second)
            .insert(NodeId("hull_1".to_string()));
        app.update();
        assert_eq!(
            said(&app).as_deref(),
            Some("two nodes are both called 'hull_1' - rename one"),
            "a renamed id is a frame the gate has to let through"
        );

        clear_status(&mut app);
        app.world_mut().entity_mut(second).remove::<NodeId>();
        app.update();
        app.world_mut()
            .entity_mut(second)
            .insert(NodeId("hull_1".to_string()));
        app.update();
        assert_eq!(
            said(&app).as_deref(),
            Some("two nodes are both called 'hull_1' - rename one"),
            "the same clash came back: a gate blind to the id going away leaves \
             the latch set, and the second refusal is never said"
        );
    }

    /// What the rail would be showing.
    fn said(app: &App) -> Option<String> {
        app.world()
            .resource::<EditorStatus>()
            .line()
            .map(|(line, _)| line.to_string())
    }

    /// Blank the line, so the next assert reads a FRESH refusal rather than
    /// the one still holding from the step before.
    fn clear_status(app: &mut App) {
        *app.world_mut().resource_mut::<EditorStatus>() = EditorStatus::default();
    }

    /// The announcement is what drops a body, so the pair has to be tested
    /// together: nothing else marks a view stale any more.
    #[test]
    fn an_announced_object_takes_its_body_off() {
        let mut world = World::new();
        world.init_resource::<Messages<ObjectBodyStale>>();
        let object = world
            .spawn(ObjectNode {
                name: "rock".to_string(),
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/rock".into(),
                    radius: Meters(30.0),
                    initial_velocity: MetersPerSecond3::ZERO,
                    texture: default(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    seed: None,
                    lock_signature: None,
                }),
            })
            .id();
        let view = world.spawn((NodeView, ChildOf(object))).id();

        world.write_message(ObjectBodyStale(object));
        world
            .run_system_once(drop_edited_views)
            .expect("the drop runs");

        assert!(
            world.get_entity(view).is_err(),
            "the body came off, so the reconciler builds it again"
        );
    }

    /// And an object nobody announced keeps the body it has, however much else
    /// about the node changed.
    #[test]
    fn an_unannounced_object_keeps_its_body() {
        let mut world = World::new();
        world.init_resource::<Messages<ObjectBodyStale>>();
        let object = world
            .spawn(ObjectNode {
                name: "rock".to_string(),
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/rock".into(),
                    radius: Meters(30.0),
                    initial_velocity: MetersPerSecond3::ZERO,
                    texture: default(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    seed: None,
                    lock_signature: None,
                }),
            })
            .id();
        let view = world.spawn((NodeView, ChildOf(object))).id();

        world
            .run_system_once(drop_edited_views)
            .expect("the drop runs");

        assert!(world.get_entity(view).is_ok(), "nothing was rebuilt");
    }

    fn hull(id: &str) -> SectionConfig {
        SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                name: id.to_string(),
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        }
    }

    /// A ship node with one section node on it, at the given source.
    fn document(world: &mut World, source: SectionSource) -> (Entity, Entity) {
        let ship = world
            .spawn((
                EditorNode,
                ShipNode::default(),
                NodeId("ship_1".to_string()),
                NextChildOrdinal(1),
                Transform::default(),
                Visibility::Visible,
            ))
            .id();
        let section = world
            .spawn((
                EditorNode,
                SectionNode {
                    source,
                    binds: vec![],
                },
                NodeId("hull_1".to_string()),
                Transform::from_xyz(1.0, 2.0, 3.0),
                Visibility::Inherited,
                ChildOf(ship),
            ))
            .id();
        (ship, section)
    }

    fn views(world: &mut World) -> usize {
        world
            .query_filtered::<(), With<NodeView>>()
            .iter(world)
            .count()
    }

    /// The point of the whole split: leaving the editor takes the BODIES and
    /// leaves the document, so a second visit rebuilds the same ship under the
    /// same ids. The old path re-keyed two maps onto whatever entities it
    /// happened to spawn, which is why a saved file was impossible.
    #[test]
    fn a_document_outlives_its_views_and_keeps_its_ids() {
        let mut world = World::new();
        let (_, section) = document(&mut world, SectionSource::Inline(hull("hull")));

        world
            .run_system_once(rebuild_node_views)
            .expect("the view rebuild runs");
        assert_eq!(views(&mut world), 1, "the section got a body");

        // What DespawnOnExit(Editor) does on the way out to the scenario.
        let view: Vec<Entity> = world
            .query_filtered::<Entity, With<NodeView>>()
            .iter(&world)
            .collect();
        for entity in view {
            world.despawn(entity);
        }
        assert_eq!(views(&mut world), 0);

        world
            .run_system_once(rebuild_node_views)
            .expect("the view rebuild runs");

        assert_eq!(views(&mut world), 1, "and a new one on the way back in");
        assert_eq!(
            world.get::<NodeId>(section),
            Some(&NodeId("hull_1".to_string())),
            "the id is the same id, not a re-derived one"
        );
        assert_eq!(
            world.get::<Transform>(section).map(|t| t.translation),
            Some(Vec3::new(1.0, 2.0, 3.0)),
            "and so is the pose"
        );
    }

    /// A section that names a catalog prototype is REBUILT rather than dropped.
    /// The old rebuild inlined-or-discarded, which is the direct blocker on ever
    /// loading a file that references the catalog.
    #[test]
    fn a_prototype_sourced_section_is_rebuilt_from_the_catalog() {
        let mut world = World::new();
        world.insert_resource(GameSections(vec![hull("hull")]));
        document(&mut world, SectionSource::prototype("hull"));

        world
            .run_system_once(rebuild_node_views)
            .expect("the view rebuild runs");

        assert_eq!(views(&mut world), 1, "the prototype resolved to a body");
    }

    /// A prototype a mod overlay dropped leaves the section in the document with
    /// nothing to show, rather than deleting the player's work.
    #[test]
    fn a_missing_prototype_keeps_the_section_and_shows_nothing() {
        let mut world = World::new();
        world.insert_resource(GameSections(vec![]));
        let (_, section) = document(&mut world, SectionSource::prototype("gone"));

        world
            .run_system_once(rebuild_node_views)
            .expect("the view rebuild runs");

        assert_eq!(views(&mut world), 0);
        assert!(
            world.get::<SectionNode>(section).is_some(),
            "the section is still in the document"
        );
    }

    /// Entering a ship takes every other ship off the stage - the meshes AND
    /// the picking, because an invisible collider would still eat clicks.
    #[test]
    fn entering_a_ship_hides_and_unpicks_its_siblings() {
        let mut world = World::new();
        let (first, _) = document(&mut world, SectionSource::Inline(hull("hull")));
        let (second, second_section) = document(&mut world, SectionSource::Inline(hull("hull")));
        world
            .run_system_once(rebuild_node_views)
            .expect("the view rebuild runs");
        world.insert_resource(EditContext {
            path: vec![Entity::PLACEHOLDER, first],
        });

        let view_of = |world: &mut World, section: Entity| {
            world
                .query_filtered::<(Entity, &ChildOf), With<NodeView>>()
                .iter(world)
                .find(|(_, owner)| owner.parent() == section)
                .map(|(view, _)| view)
                .expect("the section grew a view")
        };

        world
            .run_system_once(sync_ship_focus)
            .expect("the focus sync runs");
        assert_eq!(world.get::<Visibility>(first), Some(&Visibility::Visible));
        assert_eq!(
            world.get::<Visibility>(second),
            Some(&Visibility::Hidden),
            "the sibling leaves the stage"
        );
        let hidden_view = view_of(&mut world, second_section);
        assert_eq!(
            world.get::<Pickable>(hidden_view),
            Some(&Pickable::IGNORE),
            "and its colliders leave the pointer's way"
        );

        world.resource_mut::<EditContext>().exit();
        world
            .run_system_once(sync_ship_focus)
            .expect("the focus sync runs");
        assert_eq!(world.get::<Visibility>(second), Some(&Visibility::Visible));
        assert_eq!(
            world.get::<Pickable>(hidden_view),
            None,
            "back at the scenario node the default picking is restored"
        );
    }

    /// A placed section INHERITS its ship's visibility. `Visibility::Visible`
    /// overrides a hidden ancestor in bevy, so sections spawned with it stayed
    /// on screen after `sync_ship_focus` hid their ship - the focus tests all
    /// passed by reading the ship's own component while the live stage showed
    /// every ship at once.
    #[test]
    fn a_placed_section_inherits_its_ships_visibility() {
        let mut world = World::new();
        let ship = world
            .spawn((ShipNode::default(), NextChildOrdinal::default()))
            .id();
        let section = world
            .run_system_once(move |mut commands: Commands| {
                insert_section_node(
                    &mut commands,
                    ship,
                    NodeId("hull_1".to_string()),
                    &hull("hull"),
                    Transform::default(),
                    vec![],
                )
            })
            .expect("the section spawner runs");

        assert_eq!(
            world.get::<Visibility>(section),
            Some(&Visibility::Inherited),
            "an explicit Visible would override the hidden ship above it"
        );
    }

    /// A part placed from the gallery NAMES the catalog part it came from.
    ///
    /// The placement is the moment the choice is made, and copying the config
    /// in here would be a part that stopped following the one it was built
    /// from before the builder had touched it - and would leave every tuned
    /// field of every new ship saved as an inline config.
    #[test]
    fn a_placed_section_names_the_catalog_part_it_was_built_from() {
        let mut world = World::new();
        let ship = world
            .spawn((ShipNode::default(), NextChildOrdinal::default()))
            .id();
        let section = world
            .run_system_once(move |mut commands: Commands| {
                insert_section_node(
                    &mut commands,
                    ship,
                    NodeId("hull_1".to_string()),
                    &hull("block_hull"),
                    Transform::default(),
                    vec![],
                )
            })
            .expect("the section spawner runs");

        let node = world
            .get::<SectionNode>(section)
            .expect("the placement spawned a section node");
        assert!(
            matches!(
                &node.source,
                SectionSource::Prototype { id, patch }
                    if id == "block_hull" && patch.is_empty()
            ),
            "a reference with nothing of its own yet: {:?}",
            node.source
        );
    }

    /// Back to Main Menu ends the session, and the session owns the document:
    /// the whole tree goes, and nothing keeps pointing into it.
    #[test]
    fn leaving_the_session_deletes_the_document() {
        let mut world = World::new();
        world.init_resource::<EditContext>();
        world.init_resource::<SelectedNode>();
        world
            .run_system_once(ensure_document)
            .expect("the document is created");
        let scenario = world
            .resource::<EditContext>()
            .scenario()
            .expect("the document exists");
        let ship = world
            .spawn((
                ShipNode::default(),
                NodeId("ship_1".to_string()),
                NextChildOrdinal::default(),
                ChildOf(scenario),
            ))
            .id();
        world.resource_mut::<EditContext>().enter(ship);
        world.resource_mut::<SelectedNode>().set(Some(ship));

        world
            .run_system_once(teardown_document)
            .expect("the teardown runs");

        assert_eq!(
            world.query::<&EditorNode>().iter(&world).count(),
            0,
            "the scenario node takes its whole subtree with it"
        );
        assert!(world.resource::<EditContext>().path.is_empty());
        assert_eq!(world.resource::<SelectedNode>().primary(), None);

        // And the next entry starts a fresh document rather than resuming.
        world
            .run_system_once(ensure_document)
            .expect("the document check runs");
        assert_ne!(
            world.resource::<EditContext>().scenario(),
            Some(scenario),
            "a later Sandbox entry founds a new scenario"
        );
    }

    /// The sandbox range is a DOCUMENT now, not a table the hand-off reads:
    /// founding one stands the whole world up as nodes.
    ///
    /// Under the AUTHORED ids, not minted ones. The scenario's own events name
    /// `picket_warden` and `beacon_veil`; re-keying the world on placement
    /// order would leave every one of them pointing at nothing.
    #[test]
    fn a_new_document_stands_the_default_world_up_under_its_authored_ids() {
        let mut world = World::new();
        world.insert_resource(crate::scenario::range_test_catalog());
        world.init_resource::<EditContext>();
        world.init_resource::<SelectedNode>();

        world
            .run_system_once(ensure_document)
            .expect("the document is created");

        let mut standing: Vec<String> = world
            .query_filtered::<&NodeId, Or<(With<ObjectNode>, With<ShipNode>)>>()
            .iter(&world)
            .map(|id| id.0.clone())
            .collect();
        standing.sort();
        let mut authored: Vec<String> =
            default_world_objects(Some(&crate::scenario::range_test_catalog()))
                .iter()
                .map(|object| object.base.id.clone())
                .collect();
        authored.sort();
        assert_eq!(standing, authored, "the whole range came up as nodes");

        // The HULLS came up as ships, sections and all: a hulk the document
        // held as an opaque object was one a double click could not open.
        let hulks: Vec<&NodeId> = world
            .query_filtered::<&NodeId, With<ShipNode>>()
            .iter(&world)
            .filter(|id| id.0.starts_with("hulk_"))
            .collect();
        assert_eq!(hulks.len(), 5, "every target hulk is a ship node");
        assert!(
            world
                .query_filtered::<&NodeId, With<ShipNode>>()
                .iter(&world)
                .any(|id| id.0 == "picket_warden"),
            "and so is every picket, under the id the wake handler flips"
        );
        assert!(
            world.query::<&SectionNode>().iter(&world).count() > 5,
            "a seeded hull's sections are nodes of their own"
        );

        // And once only: a second entry into the editor finds the world it
        // left rather than standing a second copy of it up beside the first.
        world
            .run_system_once(ensure_document)
            .expect("the document check runs");
        assert_eq!(
            world
                .query_filtered::<(), Or<(With<ObjectNode>, With<ShipNode>)>>()
                .iter(&world)
                .count(),
            authored.len()
        );
    }

    /// Entering a ship takes the WORLD off the stage, not just the sibling
    /// ships. A ship is edited in clear space: the builder's founding click
    /// needs empty space under the pointer, and a rock parked between the
    /// camera and the build plane would eat it.
    #[test]
    fn entering_a_ship_takes_the_world_off_the_stage() {
        let mut world = World::new();
        let (ship, _) = document(&mut world, SectionSource::Inline(hull("hull")));
        let rock = world
            .spawn((
                EditorNode,
                ObjectChoice::Asteroid
                    .stock(Some(&crate::node::test_rocks()))
                    .unwrap(),
                NodeId("asteroid_1".to_string()),
                Transform::default(),
                Visibility::Inherited,
            ))
            .id();
        world.insert_resource(EditContext {
            path: vec![Entity::PLACEHOLDER, ship],
        });

        world
            .run_system_once(sync_ship_focus)
            .expect("the focus sync runs");
        assert_eq!(
            world.get::<Visibility>(rock),
            Some(&Visibility::Hidden),
            "the world leaves the stage with the sibling ships"
        );

        world.resource_mut::<EditContext>().exit();
        world
            .run_system_once(sync_ship_focus)
            .expect("the focus sync runs");
        assert_eq!(
            world.get::<Visibility>(rock),
            Some(&Visibility::Visible),
            "and comes back when the editor does"
        );
    }

    /// An object node is model-only; the body under it is a view like any
    /// other, spawned once and reconciled rather than respawned - a view per
    /// frame would flicker the whole range.
    #[test]
    fn an_object_node_grows_one_view_and_keeps_it() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Mesh>();
        app.init_asset::<StandardMaterial>();
        // The planet preview draws the real surface, so the art param reaches
        // for this asset whatever kind the node holds.
        app.init_asset::<PlanetSurfaceMaterial>();
        app.init_asset::<PlanetAtmosphereMaterial>();
        app.init_asset::<DecorativeScatterMaterial>();
        let node = app
            .world_mut()
            .spawn((
                EditorNode,
                // The anchor: the one stock kind that reaches for no texture,
                // so the test needs no asset directory behind it.
                ObjectChoice::Anchor.stock(None).unwrap(),
                NodeId("anchor_1".to_string()),
                Transform::default(),
                Visibility::Inherited,
            ))
            .id();

        let views = |app: &mut App| {
            app.world_mut()
                .query_filtered::<&ChildOf, With<NodeView>>()
                .iter(app.world())
                .filter(|owner| owner.parent() == node)
                .count()
        };

        app.world_mut()
            .run_system_once(sync_object_views)
            .expect("the object view sync runs");
        assert_eq!(views(&mut app), 1, "the node got a body");

        app.world_mut()
            .run_system_once(sync_object_views)
            .expect("the object view sync runs");
        assert_eq!(views(&mut app), 1, "and not a second one on the next pass");
    }

    /// Enter/exit is a path, so exiting has somewhere to return to - and the
    /// scenario node is the floor, because there is nothing outside the
    /// document to back out into.
    #[test]
    fn the_context_enters_exits_and_never_pops_the_scenario_node() {
        let scenario = Entity::from_raw_u32(1).expect("a test entity id");
        let first = Entity::from_raw_u32(2).expect("a test entity id");
        let second = Entity::from_raw_u32(3).expect("a test entity id");

        let mut context = EditContext {
            path: vec![scenario],
        };
        assert_eq!(context.scenario(), Some(scenario));
        assert_eq!(context.ship(), None, "the document opens outside any ship");

        context.enter(first);
        assert_eq!(context.ship(), Some(first));
        assert_eq!(context.current(), Some(first));

        // Entering a SIBLING is an enter, not a nest: a ship is never inside
        // another ship.
        context.enter(second);
        assert_eq!(context.path, vec![scenario, second]);
        assert_eq!(context.ship(), Some(second));

        context.exit();
        assert_eq!(context.current(), Some(scenario));
        assert_eq!(context.ship(), None);

        context.exit();
        assert_eq!(
            context.path,
            vec![scenario],
            "the scenario node is the floor"
        );
    }

    /// Two rows with the same text are two rows nothing can tell apart, so the
    /// editor names the id rather than leaving the builder to find the pair.
    #[test]
    fn two_children_wearing_one_id_are_reported_by_name() {
        let mut world = World::new();
        world.init_resource::<crate::config::EditorStatus>();
        world.init_resource::<Time>();
        let scenario = world.spawn(ScenarioNode::default()).id();
        world.spawn((NodeId("rock_1".to_string()), ChildOf(scenario)));
        world.spawn((NodeId("rock_2".to_string()), ChildOf(scenario)));

        world
            .run_system_once(report_duplicate_ids)
            .expect("the check runs");
        assert_eq!(
            world.resource::<crate::config::EditorStatus>().line(),
            None,
            "distinct ids are not worth saying anything about"
        );

        world.spawn((NodeId("rock_1".to_string()), ChildOf(scenario)));
        world
            .run_system_once(report_duplicate_ids)
            .expect("the check runs");
        let (line, _) = world
            .resource::<crate::config::EditorStatus>()
            .line()
            .expect("a clash is said");
        assert!(
            line.contains("rock_1"),
            "the line must NAME the id, not just report a clash; it read {line:?}"
        );
    }
}
