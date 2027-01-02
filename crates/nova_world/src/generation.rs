//! The generation mechanisms: the untrusted [`SectorManifest`] a generator
//! returns, and the check that turns it into a trusted [`SectorDescription`]
//! before a worker prepares it.
//!
//! PURE. Nothing here touches a `World`, reads a resource or draws from the
//! ambient RNG, which is what lets [`prepare_sector`] run on a worker and what
//! makes a cell the same cell in any visit order. A [`SectorGenerator`] is
//! held to the same rule: it gets a seed, an edge and a coordinate, and
//! nothing else.
//!
//! RECORD RULE. Each generated record is its [`GeneratedBodyId`], its
//! placement and the whole scenario spawn config the object is built from:
//! [`SectorAsteroid`] carries an [`AsteroidConfig`], [`SectorPlanet`] a
//! [`PlanetConfig`], [`SectorShip`] a [`SpaceshipConfig`], [`SectorStation`]
//! a [`StationConfig`] with its [`StationDesign`] inline. Facts only the
//! generator knows (a ship's rotation, clearance, condition, civilization and
//! role; a station's rotation, clearance and civilization) sit beside the
//! config, never inside a hidden default. Materialization adds only the pose,
//! the id, the derived name and the derelict marker; rocks and planetoids
//! spawn at identity rotation, a rock named by its kind and a planetoid by the
//! name its record carries.
//!
//! OWNERSHIP. A worker reads the configs and never resolves an asset or a
//! catalog. Every asset ref in a record must be a path, so the record saves
//! and compares the same in any run; [`validate_manifest`] refuses a runtime
//! handle. A rock's prepared geometry holds only its seed and radius, and the
//! spawn pairs it with the record's config. A planetoid's prepared surface
//! carries its own config. Section prototypes resolve against the catalog on
//! the main thread.
//!
//! NAMING. A worker-prepared pair is `PreparedSector<Name>` for the record
//! `Sector<Name>`: a `body` field holds the record, and the payload field is
//! named for what its owner prepares. [`SectorAsteroid`] pairs with
//! `geometry` and [`SectorPlanet`] with `surface`, because the two payloads
//! own different data. A record with nothing to prepare on the worker, such
//! as [`SectorShip`], has no pair and travels alone.

use std::{collections::BTreeSet, sync::Arc};

use bevy::{log::info_span, math::Quat, world_serialization::WorldAsset};
use nova_events::prelude::{GeneratedBodyId, Meters, Meters3, MetersPerSecond3, OWNED_HULL_STEM};
use nova_gameplay::prelude::{
    AssetRef, CargoCanister, CivilizationId, ClusterType, ItemDesignId, ShipRoleType,
    StationAssignment, TraderMarket, WorkerRunType,
};
use nova_scenario::prelude::{
    detection_fault, is_asteroid_kind, patrol_stops_fault, prepare_planet_lod,
    prepare_streamed_asteroid_geometry, resolve_ship_design, AIControllerConfig, AsteroidConfig,
    CloudConfig, GameShipDesigns, PlanetConfig, PlanetLodTier, PreparedAsteroid, PreparedPlanet,
    SectionSource, ShipDesign, ShipDesignSource, ShipVoice, SpaceshipConfig, SpaceshipController,
    StationConfig, StationDesign, StationDesignSource, ASTEROID_GEOMETRIC_FACTOR_MAX,
};
use nova_ship::prelude::GameSections;

use crate::{
    frozen::{with_docked, FrozenBody, FrozenSector, PreparedFrozenBody},
    SectorCoord, SectorFault, SectorGenerationInput, SectorGenerator, WorldConfig,
};

/// One generated rock, in world meters.
#[derive(Clone, Debug)]
pub struct SectorAsteroid {
    /// The rock's scenario id.
    pub id: GeneratedBodyId,
    /// Where it stands, in meters from the world origin.
    pub position: Meters3,
    /// The rock as the spawn builds it. `seed` is `Some`: the generator pins
    /// the silhouette, the spawn never derives one. `texture` and
    /// `destroy_sound` are paths: a saved cell names them on disk. A
    /// `lock_signature` override is a finite positive length.
    /// [`validate_manifest`] refuses each otherwise.
    pub config: AsteroidConfig,
}

impl SectorAsteroid {
    /// The silhouette seed the generator pinned.
    ///
    /// # Panics
    ///
    /// On an entry with none. [`validate_manifest`] refuses one, so a
    /// description never panics here.
    pub fn seed(&self) -> u32 {
        self.config.seed.unwrap_or_else(|| {
            panic!(
                "nova_world: rock '{}' pins no silhouette seed; validate_manifest refuses one",
                self.id
            )
        })
    }
}

/// One generated planetoid: a real [`PlanetConfig`], not a big rock. A
/// visited cell's record keeps it as its generation described it.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SectorPlanet {
    /// The planetoid's scenario id.
    pub id: GeneratedBodyId,
    /// Where it stands, in meters from the world origin.
    pub position: Meters3,
    /// What the world is called: the target inset and the Map read it. The
    /// generator names it, so the same seed names it the same on every visit
    /// and after a Load. Never blank; [`validate_manifest`] refuses one.
    pub name: String,
    /// The world it is, ready for `prepare_planet`.
    pub config: PlanetConfig,
}

impl SectorPlanet {
    /// Refuse a planetoid that is wrong on its own, as [`validate_manifest`]
    /// does for a generated one: a visited cell's saved planetoid reads
    /// through this.
    ///
    /// # Errors
    ///
    /// A non-finite position, a blank name, a config
    /// [`PlanetConfig::validate`] refuses, or no finite positive body radius.
    pub fn check(&self) -> Result<(), SectorFault> {
        if !position_is_finite(self.position) {
            return Err(SectorFault::InvalidGeometry {
                id: self.id.to_string(),
            });
        }
        check_sector_planet(self).map(|_| ())
    }
}

/// One generated cloud of dust or gas. Nothing collides with it, so it may
/// stand over rocks and ships. A visited cell's record keeps it as its
/// generation described it.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SectorCloud {
    /// The cloud's scenario id.
    pub id: GeneratedBodyId,
    /// Where its middle stands, in meters from the world origin.
    pub position: Meters3,
    /// The cloud it is.
    pub config: CloudConfig,
}

impl SectorCloud {
    /// Refuse a cloud that is wrong on its own, as [`validate_manifest`] does
    /// for a generated one: a visited cell's saved cloud reads through this.
    ///
    /// # Errors
    ///
    /// A non-finite position, or a config [`CloudConfig::validate`] refuses.
    pub fn check(&self) -> Result<(), SectorFault> {
        if !position_is_finite(self.position) {
            return Err(SectorFault::InvalidGeometry {
                id: self.id.to_string(),
            });
        }
        self.config
            .validate()
            .map_err(|value| refuse(&self.id, "config", value))
    }
}

/// Whether a generated ship still works or is a derelict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SectorShipConditionType {
    /// Powered and unpiloted: every system works, and nothing flies it.
    Intact,
    /// A derelict: its hull and docking ports stay live, and every other
    /// section spawns inactive.
    Derelict,
}

impl SectorShipConditionType {
    /// What the canonical description calls the condition.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Intact => "intact",
            Self::Derelict => "derelict",
        }
    }
}

/// One generated ship: where a hull stands, what it is, and the spawn that
/// builds it. A held ship's record keeps it whole.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SectorShip {
    /// The ship's scenario id.
    pub id: GeneratedBodyId,
    /// Where its root floats, in meters from the world origin.
    pub position: Meters3,
    /// Its full orientation: a finite unit quaternion.
    pub rotation: Quat,
    /// The radius around the root that holds the whole hull in any
    /// orientation. At most [`SECTOR_SHIP_CLEARANCE_MAX`].
    pub clearance: Meters,
    /// Whether it works or is a derelict. A derelict spawns with every
    /// section but hull and docking port inactive.
    pub condition: SectorShipConditionType,
    /// The civilization it belongs to, or belonged to as a derelict.
    pub civilization: CivilizationId,
    /// What it was built for. A derelict keeps its former role.
    pub role: ShipRoleType,
    /// The ship as the spawn builds it, whole: the generator states the
    /// design (inline, every section a prototype of the loaded catalog, every
    /// voice sound a path), the look it wears, who
    /// flies it, its side (`Some`), its motion, its stock, whether it may be
    /// looted and its balance. Materialization adds nothing. A derelict is
    /// flown by nobody; [`validate_manifest`] refuses an AI on one, a player
    /// on any, a catalog design and a `None` side.
    pub spawn: SpaceshipConfig,
    /// What it prices its trades by, `None` on a derelict, which does not
    /// trade. The spawn puts it on the root.
    pub market: Option<TraderMarket>,
    /// The station it works for and the run it flies, `None` on a ship that
    /// is no station's worker. The spawn puts it on the root.
    /// [`validate_manifest`] refuses one on a derelict, one whose station is
    /// not a living station of the same manifest, a mining run whose site is
    /// not a rock of it, and a patrol that does not circle its station.
    pub assignment: Option<StationAssignment>,
}

impl SectorShip {
    /// Refuse a ship that is wrong on its own, as [`validate_manifest`]
    /// does for a generated one: a saved held ship's descriptor reads through
    /// this.
    ///
    /// # Errors
    ///
    /// The first field [`validate_manifest`] refuses for the ship alone. Its
    /// cell, overlap and assignment need the whole manifest.
    pub fn check(&self) -> Result<(), SectorFault> {
        check_sector_ship(self)
    }

    /// Every item id the ship names: its opening hold stock and its market's
    /// targets.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.spawn
            .inventory
            .stacks()
            .map(|(item, _)| item)
            .chain(self.market.iter().flat_map(|market| market.target.keys()))
    }

    /// The inline design.
    ///
    /// # Panics
    ///
    /// On a design that names a catalog prototype. [`validate_manifest`]
    /// refuses one, so a description never panics here.
    pub fn design(&self) -> &ShipDesign {
        match &self.spawn.design {
            ShipDesignSource::Inline(design) => design,
            ShipDesignSource::Prototype { id, .. } => panic!(
                "nova_world: ship '{}' names the catalog design '{id}'; validate_manifest refuses \
                 one",
                self.id
            ),
        }
    }
}

/// One generated station: a parked hull a civilization keeps, or the dead
/// one an extinct civilization left. A held station's record keeps it whole.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SectorStation {
    /// The station's scenario id.
    pub id: GeneratedBodyId,
    /// Where its root stands, in meters from the world origin.
    pub position: Meters3,
    /// Its full orientation: a finite unit quaternion.
    pub rotation: Quat,
    /// The radius around the root that holds the whole hull in any
    /// orientation. At most [`SECTOR_STATION_CLEARANCE_MAX`].
    pub clearance: Meters,
    /// The civilization that keeps it, or kept it as a dead station.
    pub civilization: CivilizationId,
    /// The spawn: the design inline and whole, so a worker resolves nothing,
    /// its hull checked like a ship's inline design; `derelict` marks a dead
    /// station, whose hull spawns inactive and lootable with no service.
    /// [`validate_manifest`] refuses a catalog design and an authored
    /// scarcity table (`spawn.market`).
    pub spawn: StationConfig,
    /// What it prices its trades by, `None` on a dead station, which does
    /// not trade. The spawn puts it on the root.
    pub market: Option<TraderMarket>,
}

impl SectorStation {
    /// Refuse a station that is wrong on its own, as [`SectorShip::check`]
    /// does for a ship.
    ///
    /// # Errors
    ///
    /// The first field [`validate_manifest`] refuses for the station alone,
    /// a catalog design among them.
    pub fn check(&self) -> Result<(), SectorFault> {
        check_sector_station(self)
    }

    /// Every item id the station names: its opening hold stock and its
    /// market's targets.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.spawn
            .inventory
            .stacks()
            .map(|(item, _)| item)
            .chain(self.market.iter().flat_map(|market| market.target.keys()))
    }

    /// The inline design.
    ///
    /// # Panics
    ///
    /// On a design that names a catalog prototype. [`validate_manifest`]
    /// refuses one, so a description never panics here.
    pub fn design(&self) -> &StationDesign {
        match &self.spawn.design {
            StationDesignSource::Inline(design) => design,
            StationDesignSource::Prototype(id) => panic!(
                "nova_world: station '{}' names the catalog design '{id}'; validate_manifest \
                 refuses one",
                self.id
            ),
        }
    }

    /// Whether the station is dead: the spawn-time strip of a living
    /// design, never a second design.
    pub fn is_dead(&self) -> bool {
        self.spawn.derelict
    }

    /// What the canonical description calls the condition.
    pub fn condition_label(&self) -> &'static str {
        if self.is_dead() {
            "dead"
        } else {
            "living"
        }
    }
}

/// One canister placed with a newly generated cell.
#[derive(Clone, Debug)]
pub struct SectorCanister {
    /// The entry's placement id, used to compare plans and report faults.
    /// The spawned canister gets the normal durable runtime id.
    pub id: GeneratedBodyId,
    /// The canister center, in world meters.
    pub position: Meters3,
    /// The canister's starting velocity, in meters per second.
    pub velocity: MetersPerSecond3,
    /// A valid, non-empty load for one canister.
    pub contents: CargoCanister,
    /// The canister model. The generator supplies an asset path for saves.
    pub mesh: AssetRef<WorldAsset>,
}

/// The clearance sphere around the shipped 9.4 by 5.8 by 5.8 m canister.
pub const SECTOR_CANISTER_CLEARANCE: Meters = Meters(7.0);

/// What a [`SectorGenerator`] says one cell holds. UNTRUSTED.
///
/// Public fields, because a generator outside this crate builds it. Nothing
/// downstream reads one: [`validate_manifest`] checks it against every rule
/// materialization relies on and only then hands back a
/// [`SectorDescription`].
#[derive(Clone, Debug)]
pub struct SectorManifest {
    /// The cell described.
    pub coord: SectorCoord,
    /// The type of every cluster with at least one body in the cell, in the
    /// generator's order. The player's chart records it when the player
    /// enters the cell. A generator with no clusters leaves it empty.
    pub cluster_types: Vec<ClusterType>,
    /// The rocks, in generation order.
    pub asteroids: Vec<SectorAsteroid>,
    /// The planetoids, in generation order.
    pub planets: Vec<SectorPlanet>,
    /// The ships, in generation order.
    pub ships: Vec<SectorShip>,
    /// The stations, in generation order.
    pub stations: Vec<SectorStation>,
    /// The loose cargo, in generation order.
    pub canisters: Vec<SectorCanister>,
    /// The clouds, in generation order.
    pub clouds: Vec<SectorCloud>,
}

/// One sector's contents after [`validate_manifest`] accepted them: what
/// `materialize_sector` is allowed to spawn.
///
/// TRUSTED. The fields are private and there is no other constructor, so a
/// value of this type is proof that every rule materialization relies on
/// held, whichever generator wrote the manifest.
#[derive(Clone, Debug)]
pub struct SectorDescription {
    pub(crate) coord: SectorCoord,
    pub(crate) cluster_types: Vec<ClusterType>,
    pub(crate) asteroids: Vec<SectorAsteroid>,
    pub(crate) planets: Vec<SectorPlanet>,
    pub(crate) ships: Vec<SectorShip>,
    pub(crate) stations: Vec<SectorStation>,
    pub(crate) canisters: Vec<SectorCanister>,
    pub(crate) clouds: Vec<SectorCloud>,
}

impl SectorDescription {
    /// The cell described.
    pub fn coord(&self) -> SectorCoord {
        self.coord
    }

    /// The type of every cluster with at least one body in the cell.
    pub fn cluster_types(&self) -> &[ClusterType] {
        &self.cluster_types
    }

    /// The rocks, in generation order.
    pub fn asteroids(&self) -> &[SectorAsteroid] {
        &self.asteroids
    }

    /// The planetoids, in generation order.
    pub fn planets(&self) -> &[SectorPlanet] {
        &self.planets
    }

    /// The ships, in generation order.
    pub fn ships(&self) -> &[SectorShip] {
        &self.ships
    }

    /// The stations, in generation order.
    pub fn stations(&self) -> &[SectorStation] {
        &self.stations
    }

    /// The loose cargo, in generation order.
    pub fn canisters(&self) -> &[SectorCanister] {
        &self.canisters
    }

    /// The clouds, in generation order.
    pub fn clouds(&self) -> &[SectorCloud] {
        &self.clouds
    }

    /// The placement ids of the cell's objects, in order: rocks,
    /// planetoids, ships, stations, cargo canisters and clouds.
    pub fn object_ids(&self) -> Vec<GeneratedBodyId> {
        self.asteroids
            .iter()
            .map(|body| body.id.clone())
            .chain(self.planets.iter().map(|planet| planet.id.clone()))
            .chain(self.ships.iter().map(|ship| ship.id.clone()))
            .chain(self.stations.iter().map(|station| station.id.clone()))
            .chain(self.canisters.iter().map(|canister| canister.id.clone()))
            .chain(self.clouds.iter().map(|cloud| cloud.id.clone()))
            .collect()
    }

    /// How many entities the cell's root will own.
    pub fn object_count(&self) -> usize {
        self.asteroids.len()
            + self.planets.len()
            + self.ships.len()
            + self.stations.len()
            + self.canisters.len()
            + self.clouds.len()
    }

    /// The description as one comparable block of text.
    ///
    /// What "the same sector" MEANS, written down: two generations are the
    /// same when this matches. Positions and radii are printed at centimeter
    /// resolution and yaw at a ten-thousandth of a radian, deliberately
    /// rounded, so the comparison is a fact about the generator and not about
    /// the last bit of an f32. A rock's velocity and a planetoid's
    /// fields - relief, sea level, mass, lock signature and ring - are authoring
    /// values, not placement: they are printed exact, as the shortest text
    /// that reads back to the same f32, and `None` prints apart from every
    /// `Some`. Rounding them would call two different worlds the same one.
    /// A rock's texture, destroy sound and lock signature, a ship's stock,
    /// side, capabilities, loot flag, civilization, role, design integrity,
    /// design voice, its look, each section's prototype patch and its controller
    /// apart from its route print through `Debug`: field by field in
    /// declaration order, a float as the shortest text that reads back to it,
    /// a non-finite float as `NaN` or `inf`, apart from `None`. A ship's
    /// credits print their balance; an AI's route prints each waypoint as
    /// placement with its stop. An asset handle prints its runtime id, so a
    /// config that carries one compares equal only within one run;
    /// [`validate_manifest`] refuses one, so a description carries none.
    pub fn canonical(&self) -> String {
        let point = |position: Meters3| {
            let p = position.get();
            format!("{:.2} {:.2} {:.2}", p.x, p.y, p.z)
        };
        let mut out = format!("{}\n", self.coord);
        for body in &self.asteroids {
            let config = &body.config;
            out.push_str(&format!(
                "asteroid {} {} r{:.2} {} seed {:?} velocity {:?} texture {:?} destroy_sound {:?} \
                 lock_signature {:?}\n",
                body.id,
                point(body.position),
                config.radius.get(),
                config.kind,
                config.seed,
                config.initial_velocity.get(),
                config.texture,
                config.destroy_sound,
                config.lock_signature.map(Meters::get),
            ));
        }
        for planet in &self.planets {
            out.push_str(&format!(
                "planet {} {:?} {} {:?} r{:.2} s{} relief {:?} sea_level {:?} mass {:?} \
                 lock_signature {:?} ring {:?}\n",
                planet.id,
                planet.name,
                point(planet.position),
                planet.config.planet_type,
                planet.config.radius.get(),
                planet.config.seed,
                planet.config.relief.map(Meters::get),
                planet.config.sea_level,
                planet.config.mass,
                planet.config.lock_signature.map(Meters::get),
                planet
                    .config
                    .ring
                    .map(|ring| (ring.inner_radius.get(), ring.outer_radius.get())),
            ));
        }
        for ship in &self.ships {
            let spawn = &ship.spawn;
            let design = ship.design();
            out.push_str(&format!(
                "ship {} {} {} velocity {:?} c{:.2} {} {} {} stock {:?} credits {} side {:?} \
                 lootable {} capabilities {:?} voice {:?} look {:?}\n",
                ship.id,
                point(ship.position),
                canonical_rotation(ship.rotation),
                spawn.initial_velocity.get(),
                ship.clearance.get(),
                ship.condition.label(),
                ship.civilization,
                ship.role.label(),
                spawn.inventory.stacks().collect::<Vec<_>>(),
                spawn.credits,
                spawn.allegiance,
                spawn.lootable,
                spawn.capabilities,
                design.voice,
                spawn.look,
            ));
            match &spawn.controller {
                SpaceshipController::None => out.push_str("  controller none\n"),
                SpaceshipController::Player(config) => {
                    out.push_str(&format!("  controller player {config:?}\n"));
                }
                SpaceshipController::AI(config) => {
                    let routine = AIControllerConfig {
                        patrol: Vec::new(),
                        patrol_stops: Vec::new(),
                        ..config.clone()
                    };
                    out.push_str(&format!("  controller ai {routine:?}\n"));
                    for (index, waypoint) in config.patrol.iter().enumerate() {
                        let stop = config.patrol_stops.get(index);
                        out.push_str(&format!("  waypoint {} stop {stop:?}\n", point(*waypoint)));
                    }
                }
            }
            if let Some(assignment) = &ship.assignment {
                out.push_str(&format!(
                    "  works for {} run {:?}\n",
                    assignment.station, assignment.run
                ));
            }
            canonical_sections(&mut out, design);
        }
        for station in &self.stations {
            let spawn = &station.spawn;
            let design = station.design();
            out.push_str(&format!(
                "station {} {} {} velocity {:?} c{:.2} {} {} side {:?} \
                 stock {:?} credits {} voice {:?} look {:?}\n",
                station.id,
                point(station.position),
                canonical_rotation(station.rotation),
                spawn.initial_velocity.get(),
                station.clearance.get(),
                station.condition_label(),
                station.civilization,
                spawn.allegiance,
                spawn.inventory.stacks().collect::<Vec<_>>(),
                spawn.credits,
                design.hull.voice,
                spawn.look,
            ));
            canonical_sections(&mut out, &design.hull);
        }
        for canister in &self.canisters {
            out.push_str(&format!(
                "canister {} {} velocity {:?} stock {:?} mesh {:?}\n",
                canister.id,
                point(canister.position),
                canister.velocity.get(),
                canister.contents.stacks().collect::<Vec<_>>(),
                canister.mesh,
            ));
        }
        for cloud in &self.clouds {
            out.push_str(&format!(
                "cloud {} {} r{:.2} {:?} s{} color {:?}\n",
                cloud.id,
                point(cloud.position),
                cloud.config.radius.get(),
                cloud.config.cloud_type,
                cloud.config.seed,
                cloud.config.color,
            ));
        }
        out
    }
}

/// Each section of `design` as the canonical description prints it.
fn canonical_sections(out: &mut String, design: &ShipDesign) {
    for section in &design.sections {
        let p = section.position;
        out.push_str(&format!(
            "  section {} {} {:.3} {:.3} {:.3} {} patch {:?}\n",
            section.id,
            section.source.prototype_id(),
            p.x,
            p.y,
            p.z,
            canonical_rotation(section.rotation),
            section.source.patch(),
        ));
    }
}

/// A rotation as the canonical description prints it: `q` and `-q` are one
/// rotation, so the sign makes the first nonzero of `w`, `x`, `y`, `z`
/// positive, and each component prints to a millionth.
fn canonical_rotation(rotation: Quat) -> String {
    let components = [rotation.w, rotation.x, rotation.y, rotation.z];
    let sign = match components.iter().find(|value| **value != 0.0) {
        Some(first) if *first < 0.0 => -1.0,
        _ => 1.0,
    };
    // Adding zero turns a negative zero into a positive one.
    let [w, x, y, z] = components.map(|value| sign * value + 0.0);
    format!("q{w:.6} {x:.6} {y:.6} {z:.6}")
}

/// One sector described, validated and prepared: everything
/// `materialize_sector` needs that a worker can produce, resolved against the
/// cell's frozen record on the worker.
///
/// Built only by [`prepare_sector`] and a [`crate::SectorJob`], and the fields
/// are private. Each record travels WITH what was prepared for it: a planetoid
/// with its surface, a rock with its geometry, a frozen rock with the geometry
/// its record describes. Nothing is paired by position, so the main thread has
/// nothing to count. A ship needs no preparation: its inline design's sections
/// are resolved against the section catalog on the main thread, which is the
/// one place the catalog exists.
#[derive(Debug)]
pub struct PreparedSector {
    pub(crate) coord: SectorCoord,
    /// The description's cluster types, for the cell's root.
    pub(crate) cluster_types: Vec<ClusterType>,
    /// The planetoids: a visited cell's recorded ones, else the
    /// description's.
    pub(crate) planets: Vec<PreparedSectorPlanet>,
    /// The clouds: a visited cell's recorded ones, else the description's.
    pub(crate) clouds: Vec<SectorCloud>,
    pub(crate) bodies: PreparedBodies,
}

impl PreparedSector {
    /// The cell this was prepared for.
    pub fn coord(&self) -> SectorCoord {
        self.coord
    }

    /// Every inline design the cell spawns or holds resolves whole against
    /// `sections`: each generated ship's design and station hull, and each
    /// held ship's and station's descriptor. The spawn's resolver skips a
    /// broken section and flies the rest, so a design is resolved strictly
    /// first. The catalog is a main-thread resource, so the main thread is
    /// the first place a design can be resolved.
    ///
    /// # Errors
    ///
    /// [`SectorFault::InvalidShipDesign`] for the first body whose design
    /// does not resolve, with every resolver error.
    pub fn check_designs(&self, sections: &GameSections) -> Result<(), SectorFault> {
        let check = |id: &GeneratedBodyId, design: ShipDesignSource| {
            let (_, errors) = resolve_ship_design(&design, &GameShipDesigns::default(), sections);
            if errors.is_empty() {
                Ok(())
            } else {
                Err(SectorFault::InvalidShipDesign {
                    id: id.to_string(),
                    errors,
                })
            }
        };
        let ship = |ship: &SectorShip| check(&ship.id, ship.spawn.design.clone());
        let station = |station: &SectorStation| {
            check(
                &station.id,
                ShipDesignSource::Inline(station.design().hull.clone()),
            )
        };
        let held = |frozen: &[PreparedFrozenBody]| {
            frozen.iter().try_for_each(|body| match body {
                PreparedFrozenBody::HeldShip(held) => ship(held),
                PreparedFrozenBody::HeldStation(held) => station(held),
                PreparedFrozenBody::Body(_) => Ok(()),
            })
        };
        match &self.bodies {
            PreparedBodies::Fresh {
                ships,
                stations,
                arrivals,
                ..
            } => {
                ships.iter().try_for_each(ship)?;
                stations.iter().try_for_each(station)?;
                held(arrivals)
            }
            PreparedBodies::Thawed(frozen) => held(frozen),
        }
    }

    /// A worker prepared assets from a snapshot. At spawn, use the ledger's
    /// current hull records, and do not thaw a retired body.
    pub(crate) fn refresh_frozen(&mut self, record: &FrozenSector) {
        let (PreparedBodies::Fresh {
            arrivals: frozen, ..
        }
        | PreparedBodies::Thawed(frozen)) = &mut self.bodies;
        let by_id: std::collections::BTreeMap<_, _> = record
            .bodies()
            .iter()
            .filter_map(|body| body.id().map(|id| (id, body)))
            .collect();
        frozen.retain_mut(|body| {
            let Some(id) = body.id() else {
                return true;
            };
            let Some(current) = by_id.get(id.as_str()) else {
                return false;
            };
            body.refresh_hull(current);
            true
        });
    }
}

/// What a cell spawns beside its planetoids, decided once, on the worker,
/// from the cell's frozen record.
#[derive(Debug)]
pub(crate) enum PreparedBodies {
    /// A cell never visited: its generated bodies, plus
    /// the bodies that arrived into it while nobody held it live. A
    /// generated body an arrival overlaps is not removed.
    Fresh {
        rocks: Vec<PreparedSectorAsteroid>,
        ships: Vec<SectorShip>,
        stations: Vec<SectorStation>,
        canisters: Vec<SectorCanister>,
        arrivals: Vec<PreparedFrozenBody>,
    },
    /// A visited cell: its record is the whole truth of it, and the
    /// original generated bodies are not spawned again.
    Thawed(Vec<PreparedFrozenBody>),
}

/// One generated rock with the geometry prepared for it.
#[derive(Debug)]
pub(crate) struct PreparedSectorAsteroid {
    pub body: SectorAsteroid,
    pub geometry: PreparedAsteroid,
}

/// One generated planetoid with the surface prepared for it.
#[derive(Debug)]
pub(crate) struct PreparedSectorPlanet {
    pub body: SectorPlanet,
    pub surface: PreparedPlanet,
}

/// The largest hull clearance a generated ship may declare.
///
/// A generator measures each hull and declares the radius around its root
/// that holds it in any orientation; [`validate_manifest`] refuses a larger
/// one. The bound keeps a generator's cluster halo finite: a policy that
/// plans where hulls stand before it lays them out can reserve this radius
/// for each and know the actual hull fits inside.
pub const SECTOR_SHIP_CLEARANCE_MAX: Meters = Meters(400.0);

/// The largest clearance a generated station may declare; [`validate_manifest`]
/// refuses a larger one. A station reaches past a ship: its docking ports
/// stand at the tips of arms long enough that the largest visiting hull,
/// docked broadside at one, clears the DOCK corridor of every other.
pub const SECTOR_STATION_CLEARANCE_MAX: Meters = Meters(2_000.0);

/// How far a ship's rotation may be from unit length and still count as a
/// rotation. A generator composes it from a few `f32` products, so it cannot
/// be exact.
const ROTATION_LENGTH_TOLERANCE: f32 = 1e-4;

/// Whether two bodies keep `margin` between their clearance spheres.
///
/// The one spacing formula. [`validate_manifest`] asks it with a zero margin,
/// so it refuses only bodies that overlap. A generator's placement search asks
/// it with the margin that generator keeps, so no search can accept a pose the
/// check refuses.
pub fn bodies_clear(
    a_position: Meters3,
    a_clearance: Meters,
    b_position: Meters3,
    b_clearance: Meters,
    margin: Meters,
) -> bool {
    a_position.distance(b_position) >= a_clearance + b_clearance + margin
}

/// One object already standing in the cell, and how much room it claims.
#[derive(Clone, Copy, Debug)]
struct Occupied {
    centre: Meters3,
    clearance: Meters,
}

fn position_is_finite(position: Meters3) -> bool {
    position.get().is_finite()
}

/// The id of object `index` under `name` that a generator places in `coord`:
/// the typed [`GeneratedBodyId`], which spells itself
/// `<cell slug>_<name>_<index>`.
///
/// The slug prefix is the cross-generator contract: [`validate_manifest`]
/// refuses an id whose origin is another cell, so no two cells can claim one
/// object, and refuses an id claimed twice inside the cell.
///
/// # Panics
///
/// When `index` does not fit the id's `u32`, or `name` is not snake_case.
/// Both are a generator's fixed policy, not a runtime condition.
pub fn sector_id(coord: SectorCoord, name: &str, index: usize) -> GeneratedBodyId {
    let index = u32::try_from(index)
        .unwrap_or_else(|_| panic!("nova_world: {coord} places more than u32::MAX '{name}'"));
    GeneratedBodyId::new(coord, name, index)
}

/// Turn a generator's manifest into a trusted [`SectorDescription`], or refuse
/// it. The only constructor a description has.
///
/// A generator is outside this crate, so its answer is checked against every
/// rule `materialize_sector` and the streaming loop rely on: a finite positive
/// cell edge and a finite cell centre, refused before the manifest is read,
/// because a direct caller need not have come through [`WorldConfig::validate`]
/// and a NaN edge makes every containment test below pass; the cell it was
/// asked for; finite geometry; ids unique and prefixed with the cell's slug,
/// so two cells never claim one object; every body standing inside its own
/// cell with its whole clearance sphere, so retiring a neighbour never takes
/// it; no two bodies overlapping; shipped asteroid kinds; finite initial
/// velocities; every asset ref a path, not a runtime handle; asteroid lock
/// signatures that [`AsteroidConfig::validate_lock_signature`] accepts; and
/// planet configs that [`PlanetConfig::validate`] accepts, each planet named; and clouds that
/// [`CloudConfig::validate`] accepts, whole inside their cell. A cloud may
/// overlap a body: nothing collides with one. How many bodies a
/// generator places and how far apart it spaces them is its own policy; this
/// check only refuses what cannot be materialized. A ship's rotation must be
/// a finite unit quaternion, its declared clearance positive and at most
/// [`SECTOR_SHIP_CLEARANCE_MAX`], and its clearance sphere is the one that
/// must stand inside the cell. Its inline design is checked for what needs no
/// catalog; the strict resolve against the loaded sections is main-thread
/// work in `materialize_sector`. A station is held to the ship's pose, side
/// and hull rules, its clearance at most [`SECTOR_STATION_CLEARANCE_MAX`],
/// its spawn must name the design it carries, and two stations may not
/// share one id stem: a stem is a cluster, and a cluster holds at most one
/// station.
///
/// # Errors
///
/// [`SectorFault::Config`] on `sector_edge` for an edge that is not a finite
/// positive length, and [`SectorFault::InvalidGeometry`] for a cell whose
/// centre has no finite position in meters;
/// [`SectorFault::Manifest`] for the wrong cell, an id under the reserved
/// [`OWNED_HULL_STEM`], an object outside its cell or overlapping another, an
/// id another cell owns, a non-finite initial
/// velocity, a rock with no silhouette seed, a texture or destroy sound that
/// is a runtime handle or a lock signature that is not a finite positive
/// length, a blank planet name or a planet config [`PlanetConfig::validate`] refuses, a ship
/// clearance above the maximum, a ship design that names a catalog prototype,
/// has no sections, a repeated section id, an inline section, a non-finite
/// section pose or a presentation sound that is a runtime handle, a ship with
/// no side, flown by a player, a derelict flown by an AI, or an AI route the
/// controller could not fly, a trader with no market or a body that does
/// not trade with one, and a station assignment `check_assignment` refuses;
/// [`SectorFault::InvalidGeometry`] for non-finite geometry, a ship rotation
/// that is not a unit quaternion and a ship clearance that is not positive;
/// [`SectorFault::DuplicateId`] and [`SectorFault::UnknownKind`].
pub fn validate_manifest(
    input: SectorGenerationInput,
    manifest: SectorManifest,
) -> Result<SectorDescription, SectorFault> {
    let coord = input.coord;
    let edge = input.geometry.sector_edge;
    if !edge.get().is_finite() || edge.get() <= 0.0 {
        return Err(SectorFault::Config {
            field: "sector_edge",
            value: format!("{} m", edge.get()),
        });
    }
    let centre = coord.centre(edge);
    if !position_is_finite(centre) {
        return Err(SectorFault::InvalidGeometry { id: coord.slug() });
    }

    if manifest.coord != coord {
        return Err(SectorFault::Manifest {
            id: coord.slug(),
            field: "coord",
            value: format!("{}, not the requested {coord}", manifest.coord),
        });
    }

    let mut ids = BTreeSet::new();
    let mut standing = Vec::new();
    let mut own = |id: &GeneratedBodyId| {
        if id.origin != coord {
            return Err(SectorFault::Manifest {
                id: id.to_string(),
                field: "id",
                value: format!("generated in {}, not the requested {coord}", id.origin),
            });
        }
        // A Switch mints this stem for a player hull; a generated body under
        // it could take the id of one.
        if id.stem == OWNED_HULL_STEM {
            return Err(SectorFault::Manifest {
                id: id.to_string(),
                field: "id",
                value: format!("uses the reserved stem '{OWNED_HULL_STEM}'"),
            });
        }
        if !ids.insert(id.clone()) {
            return Err(SectorFault::DuplicateId { id: id.to_string() });
        }
        Ok(())
    };

    for body in &manifest.asteroids {
        own(&body.id)?;
        let config = &body.config;
        if !config.radius.get().is_finite() || config.radius.get() <= 0.0 {
            return Err(SectorFault::InvalidGeometry {
                id: body.id.to_string(),
            });
        }
        if !is_asteroid_kind(&config.kind) {
            return Err(SectorFault::UnknownKind {
                kind: config.kind.clone(),
            });
        }
        if !config.initial_velocity.is_finite() {
            return Err(refuse(
                &body.id,
                "initial_velocity",
                format!("{:?}", config.initial_velocity.get()),
            ));
        }
        if config.seed.is_none() {
            return Err(refuse(
                &body.id,
                "seed",
                "none; a generated rock pins its silhouette".to_string(),
            ));
        }
        if let AssetRef::Handle(handle) = &config.texture {
            return Err(refuse(
                &body.id,
                "texture",
                format!("the runtime handle {handle:?}, not an asset path"),
            ));
        }
        if let Some(AssetRef::Handle(handle)) = &config.destroy_sound {
            return Err(refuse(
                &body.id,
                "destroy_sound",
                format!("the runtime handle {handle:?}, not an asset path"),
            ));
        }
        config
            .validate_lock_signature()
            .map_err(|value| refuse(&body.id, "lock_signature", value))?;
        let clearance = Meters(config.radius.get() * ASTEROID_GEOMETRIC_FACTOR_MAX);
        stand_inside(input, &mut standing, &body.id, body.position, clearance)?;
    }
    for planet in &manifest.planets {
        own(&planet.id)?;
        let clearance = check_sector_planet(planet)?;
        stand_inside(input, &mut standing, &planet.id, planet.position, clearance)?;
    }
    for ship in &manifest.ships {
        own(&ship.id)?;
        check_sector_ship(ship)?;
        stand_inside(
            input,
            &mut standing,
            &ship.id,
            ship.position,
            ship.clearance,
        )?;
    }
    let mut station_stems = BTreeSet::new();
    for station in &manifest.stations {
        own(&station.id)?;
        if !station_stems.insert(station.id.stem.as_str()) {
            return Err(refuse(
                &station.id,
                "id",
                format!(
                    "a second station of '{}'; a cluster holds at most one",
                    station.id.stem
                ),
            ));
        }
        check_sector_station(station)?;
        stand_inside(
            input,
            &mut standing,
            &station.id,
            station.position,
            station.clearance,
        )?;
    }
    for canister in &manifest.canisters {
        own(&canister.id)?;
        if !canister.velocity.is_finite() {
            return Err(refuse(
                &canister.id,
                "velocity",
                format!("{:?}", canister.velocity.get()),
            ));
        }
        if canister.contents.is_empty() || canister.contents.stacks().any(|(_, count)| count == 0) {
            return Err(refuse(
                &canister.id,
                "contents",
                "a generated canister needs at least one positive stack".to_string(),
            ));
        }
        if let AssetRef::Handle(handle) = &canister.mesh {
            return Err(refuse(
                &canister.id,
                "mesh",
                format!("the runtime handle {handle:?}, not an asset path"),
            ));
        }
        stand_inside(
            input,
            &mut standing,
            &canister.id,
            canister.position,
            SECTOR_CANISTER_CLEARANCE,
        )?;
    }
    for cloud in &manifest.clouds {
        own(&cloud.id)?;
        cloud.check()?;
        // Its own list: a cloud overlaps what stands in it.
        stand_inside(
            input,
            &mut Vec::new(),
            &cloud.id,
            cloud.position,
            cloud.config.radius,
        )?;
    }
    for ship in &manifest.ships {
        if let Some(assignment) = &ship.assignment {
            check_assignment(&manifest, ship.condition, assignment)
                .map_err(|value| refuse(&ship.id, "assignment", value))?;
        }
    }
    let SectorManifest {
        coord,
        cluster_types,
        asteroids,
        planets,
        ships,
        stations,
        canisters,
        clouds,
    } = manifest;
    Ok(SectorDescription {
        coord,
        cluster_types,
        asteroids,
        planets,
        ships,
        stations,
        canisters,
        clouds,
    })
}

/// The [`SectorFault::Manifest`] that names `field` of the body `id`.
fn refuse(id: &GeneratedBodyId, field: &'static str, value: String) -> SectorFault {
    SectorFault::Manifest {
        id: id.to_string(),
        field,
        value,
    }
}

/// Refuse a planet that is wrong on its own: a blank name, a config
/// [`PlanetConfig::validate`] refuses, or no finite positive body radius.
/// Returns that radius, the clearance the planet stands inside its cell
/// with. Its cell, id and overlap are checked against the whole manifest
/// in [`validate_manifest`].
fn check_sector_planet(planet: &SectorPlanet) -> Result<Meters, SectorFault> {
    if planet.name.trim().is_empty() {
        return Err(refuse(&planet.id, "name", format!("{:?}", planet.name)));
    }
    planet
        .config
        .validate()
        .map_err(|fault| refuse(&planet.id, fault.field, fault.value))?;
    let clearance = planet.config.body_radius();
    if !clearance.get().is_finite() || clearance.get() <= 0.0 {
        return Err(SectorFault::InvalidGeometry {
            id: planet.id.to_string(),
        });
    }
    Ok(clearance)
}

/// Refuse a ship that is wrong on its own: a non-finite initial velocity,
/// a rotation that is not a finite unit quaternion, a clearance that is not
/// positive or is above [`SECTOR_SHIP_CLEARANCE_MAX`], a catalog design or
/// one [`check_ship_design`] refuses, no side, a controller
/// [`check_ship_controller`] refuses, or a market [`check_market`] refuses.
/// Its cell, id, overlap and assignment are checked against the whole
/// manifest in [`validate_manifest`].
fn check_sector_ship(ship: &SectorShip) -> Result<(), SectorFault> {
    let spawn = &ship.spawn;
    if !spawn.initial_velocity.is_finite() {
        return Err(refuse(
            &ship.id,
            "initial_velocity",
            format!("{:?}", spawn.initial_velocity.get()),
        ));
    }
    if !ship.rotation.is_finite()
        || (ship.rotation.length() - 1.0).abs() > ROTATION_LENGTH_TOLERANCE
    {
        return Err(SectorFault::InvalidGeometry {
            id: ship.id.to_string(),
        });
    }
    let clearance = ship.clearance.get();
    if !clearance.is_finite() || clearance <= 0.0 {
        return Err(SectorFault::InvalidGeometry {
            id: ship.id.to_string(),
        });
    }
    if ship.clearance > SECTOR_SHIP_CLEARANCE_MAX {
        return Err(refuse(
            &ship.id,
            "clearance",
            format!(
                "{clearance} m, above the {} m maximum",
                SECTOR_SHIP_CLEARANCE_MAX.get()
            ),
        ));
    }
    let design = match &spawn.design {
        ShipDesignSource::Inline(design) => design,
        ShipDesignSource::Prototype { id, .. } => {
            return Err(refuse(
                &ship.id,
                "design",
                format!("the catalog design '{id}', not an inline design"),
            ));
        }
    };
    check_ship_design(design).map_err(|value| refuse(&ship.id, "design", value))?;
    if spawn.allegiance.is_none() {
        return Err(refuse(
            &ship.id,
            "allegiance",
            "none; a generated ship states its side".to_string(),
        ));
    }
    check_ship_controller(ship.condition, &spawn.controller)
        .map_err(|value| refuse(&ship.id, "controller", value))?;
    check_market(
        ship.condition == SectorShipConditionType::Intact,
        ship.market.as_ref(),
    )
    .map_err(|value| refuse(&ship.id, "market", value))
}

/// Refuse a station that is wrong on its own: a non-finite initial
/// velocity, a rotation that is not a finite unit quaternion, a clearance
/// that is not positive or is above [`SECTOR_STATION_CLEARANCE_MAX`], a
/// catalog design or a hull [`check_ship_design`] refuses, or a market
/// [`check_market`] refuses. Its cell, id, cluster stem and overlap are
/// checked against the whole manifest in [`validate_manifest`].
fn check_sector_station(station: &SectorStation) -> Result<(), SectorFault> {
    let spawn = &station.spawn;
    if !spawn.initial_velocity.is_finite() {
        return Err(refuse(
            &station.id,
            "initial_velocity",
            format!("{:?}", spawn.initial_velocity.get()),
        ));
    }
    if !station.rotation.is_finite()
        || (station.rotation.length() - 1.0).abs() > ROTATION_LENGTH_TOLERANCE
    {
        return Err(SectorFault::InvalidGeometry {
            id: station.id.to_string(),
        });
    }
    let clearance = station.clearance.get();
    if !clearance.is_finite() || clearance <= 0.0 {
        return Err(SectorFault::InvalidGeometry {
            id: station.id.to_string(),
        });
    }
    if station.clearance > SECTOR_STATION_CLEARANCE_MAX {
        return Err(refuse(
            &station.id,
            "clearance",
            format!(
                "{clearance} m, above the {} m maximum",
                SECTOR_STATION_CLEARANCE_MAX.get()
            ),
        ));
    }
    let design = match &spawn.design {
        StationDesignSource::Inline(design) => design,
        StationDesignSource::Prototype(id) => {
            return Err(refuse(
                &station.id,
                "design",
                format!("the catalog design '{id}', not an inline design"),
            ));
        }
    };
    check_ship_design(&design.hull).map_err(|value| refuse(&station.id, "design", value))?;
    // A generated station prices by `market`. The spawn's authored scarcity
    // table does not save, so a held station's record could not keep it.
    if spawn.market.is_some() {
        return Err(refuse(
            &station.id,
            "spawn.market",
            "an authored scarcity table; a generated station prices by `market`".to_string(),
        ));
    }
    check_market(!station.is_dead(), station.market.as_ref())
        .map_err(|value| refuse(&station.id, "market", value))
}

/// Why a ship's station assignment is wrong: a derelict works for nobody,
/// its station must be a living station of `manifest`, and a mining run's
/// site must be one of its rocks.
fn check_assignment(
    manifest: &SectorManifest,
    condition: SectorShipConditionType,
    assignment: &StationAssignment,
) -> Result<(), String> {
    if condition != SectorShipConditionType::Intact {
        return Err(format!("a derelict working for '{}'", assignment.station));
    }
    match manifest
        .stations
        .iter()
        .find(|station| station.id == assignment.station)
    {
        None => {
            return Err(format!(
                "the station '{}', which the manifest lacks",
                assignment.station
            ))
        }
        Some(station) if station.is_dead() => {
            return Err(format!("the dead station '{}'", assignment.station))
        }
        Some(_) => {}
    }
    match &assignment.run {
        WorkerRunType::Mine { site, .. }
            if !manifest.asteroids.iter().any(|rock| rock.id == *site) =>
        {
            Err(format!(
                "a mining run at '{site}', which the manifest lacks"
            ))
        }
        WorkerRunType::Mine { .. }
        | WorkerRunType::Trade
        | WorkerRunType::Patrol
        | WorkerRunType::Idle => Ok(()),
    }
}

/// Why a generated body's market is wrong: a trader states one and a body
/// that does not trade (a derelict, a dead station) states none, and its
/// role preferences are finite, none below zero, summing above zero, as
/// [`nova_gameplay::prelude::price`] needs.
fn check_market(trades: bool, market: Option<&TraderMarket>) -> Result<(), String> {
    match (trades, market) {
        (true, None) => Err("none; a generated trader states its market".to_string()),
        (false, Some(_)) => Err("a market on a body that does not trade".to_string()),
        (false, None) => Ok(()),
        (true, Some(market)) => market.validate(),
    }
}

/// Refuse a controller the streamed world cannot host: a player (the
/// scenario spawns the one player), an AI on a derelict (its systems spawn
/// inactive), or an AI route the controller could not fly, by the same
/// [`patrol_stops_fault`] the scenario lint and the spawn apply, plus a
/// waypoint that is not finite, a leash or an engage delay that is not
/// finite, or a leash that is not positive.
fn check_ship_controller(
    condition: SectorShipConditionType,
    controller: &SpaceshipController,
) -> Result<(), String> {
    let config = match (condition, controller) {
        (_, SpaceshipController::Player(_)) => {
            return Err("a player; the scenario spawns the player".to_string());
        }
        (_, SpaceshipController::None) => return Ok(()),
        (SectorShipConditionType::Derelict, SpaceshipController::AI(_)) => {
            return Err("an AI on a derelict".to_string());
        }
        (SectorShipConditionType::Intact, SpaceshipController::AI(config)) => config,
    };
    if !config.patrol.iter().copied().all(position_is_finite) {
        return Err("a patrol waypoint is not finite".to_string());
    }
    if let Some(fault) = patrol_stops_fault(config).or_else(|| detection_fault(config)) {
        return Err(fault);
    }
    if let Some(leash) = config
        .leash
        .map(Meters::get)
        .filter(|leash| !leash.is_finite() || *leash <= 0.0)
    {
        return Err(format!("leash {leash} m is not a finite positive distance"));
    }
    if let Some(delay) = config.engage_delay.filter(|delay| !delay.is_finite()) {
        return Err(format!("engage delay {delay} s is not finite"));
    }
    Ok(())
}

/// Refuse a design the worker can tell is broken without the catalog: no
/// sections, a section id used twice, an inline section rather than a
/// prototype reference, a section pose that is not finite, or a voice sound
/// that is a runtime handle rather than an asset path. Whether each
/// prototype resolves is main-thread work in `materialize_sector`.
fn check_ship_design(design: &ShipDesign) -> Result<(), String> {
    // Exhaustive, so a new voice field is a compile error here until it is
    // sorted into an asset ref (checked) or a plain value (skipped).
    let ShipVoice {
        collapse_sound,
        lock_on_sound,
        lock_off_sound,
        radar_deny_sound,
        radar_retarget_sound,
        safety_on_sound,
        warn_lock_sound,
        ammo_dry_sound,
        warn_hull_sound,
        kill_confirm_sound,
        torpedo_closing_sound,
        warn_hull_fraction: _,
        rcs_loop_sound,
    } = &design.voice;
    for (field, sound) in [
        ("collapse_sound", collapse_sound),
        ("lock_on_sound", lock_on_sound),
        ("lock_off_sound", lock_off_sound),
        ("radar_deny_sound", radar_deny_sound),
        ("radar_retarget_sound", radar_retarget_sound),
        ("safety_on_sound", safety_on_sound),
        ("warn_lock_sound", warn_lock_sound),
        ("ammo_dry_sound", ammo_dry_sound),
        ("warn_hull_sound", warn_hull_sound),
        ("kill_confirm_sound", kill_confirm_sound),
        ("torpedo_closing_sound", torpedo_closing_sound),
        ("rcs_loop_sound", rcs_loop_sound),
    ] {
        if let Some(AssetRef::Handle(handle)) = sound {
            return Err(format!(
                "voice {field} is the runtime handle {handle:?}, not an asset path"
            ));
        }
    }
    if design.sections.is_empty() {
        return Err("no sections".to_string());
    }
    let mut ids = BTreeSet::new();
    for section in &design.sections {
        if !ids.insert(section.id.as_str()) {
            return Err(format!("section id '{}' used twice", section.id));
        }
        if let SectionSource::Inline(_) = section.source {
            return Err(format!(
                "section '{}' is inline, not a prototype reference",
                section.id
            ));
        }
        if !section.position.is_finite() || !section.rotation.is_finite() {
            return Err(format!("section '{}' has a non-finite pose", section.id));
        }
    }
    Ok(())
}

/// Refuse a body that does not stand wholly inside its own cell, or that
/// overlaps a body already checked.
///
/// The whole clearance sphere, not only the centre: a body across a face
/// would be retired with the neighbour. A generator's placement inset exists
/// to keep this true, and [`crate::WorldGeometry::require_owning_edge`] is how
/// it refuses a cell too narrow for its inset.
fn stand_inside(
    input: SectorGenerationInput,
    standing: &mut Vec<Occupied>,
    id: &GeneratedBodyId,
    position: Meters3,
    clearance: Meters,
) -> Result<(), SectorFault> {
    if !position_is_finite(position) {
        return Err(SectorFault::InvalidGeometry { id: id.to_string() });
    }
    let edge = input.geometry.sector_edge;
    let offset = (position.get() - input.coord.centre(edge).get()).abs();
    if SectorCoord::containing(position, edge) != input.coord
        || offset.max_element() + clearance.get() > edge.get() * 0.5
    {
        let at = position.get();
        return Err(SectorFault::Manifest {
            id: id.to_string(),
            field: "position",
            value: format!(
                "{:.0} {:.0} {:.0} m with {} m of clearance, not inside {}",
                at.x,
                at.y,
                at.z,
                clearance.get(),
                input.coord
            ),
        });
    }
    if let Some(other) = standing.iter().find(|other| {
        !bodies_clear(
            other.centre,
            other.clearance,
            position,
            clearance,
            Meters(0.0),
        )
    }) {
        let at = other.centre.get();
        return Err(SectorFault::Manifest {
            id: id.to_string(),
            field: "position",
            value: format!(
                "overlapping the body at {:.0} {:.0} {:.0} m",
                at.x, at.y, at.z
            ),
        });
    }
    standing.push(Occupied {
        centre: position,
        clearance,
    });
    Ok(())
}

/// Describe one cell and refuse the answer unless the world can materialize
/// it. PURE: the same config and coordinate give the same description, on any
/// call, in any order, with nothing live.
///
/// # Errors
///
/// Whatever [`WorldConfig::validate`], the generator or [`validate_manifest`]
/// refuses, and [`SectorFault::InvalidGeometry`] for a cell whose centre has
/// no finite position in meters - refused before [`SectorGenerator::generate`]
/// is asked, so no generator places around a centre that cannot exist. All
/// are refusals before anything spawns.
pub fn generate_sector<G: SectorGenerator>(
    config: &WorldConfig<G>,
    coord: SectorCoord,
) -> Result<SectorDescription, SectorFault> {
    let validate = info_span!("nova_world::validate_config").entered();
    config.validate()?;
    if !position_is_finite(coord.centre(config.sector_edge)) {
        return Err(SectorFault::InvalidGeometry { id: coord.slug() });
    }
    let input = config.input(coord);
    drop(validate);
    let manifest =
        info_span!("nova_world::generate").in_scope(|| config.generator.generate(input))?;
    info_span!("nova_world::validate_manifest").in_scope(|| validate_manifest(input, manifest))
}

/// Describe, check and prepare one cell: everything a sector costs except
/// the spawning. PURE, so [`crate::SectorJob`] can run it on a worker.
///
/// ONE implementation for every generator: a generator describes, and the
/// preparation of a checked description is the same work whoever wrote it.
///
/// Takes the config by value because a job answers the question it was asked:
/// a dial changed mid-flight must not silently re-aim work already in the air.
///
/// # Errors
///
/// Whatever [`generate_sector`] refuses. A sector that cannot be described is
/// never meshed, let alone spawned.
pub fn prepare_sector<G: SectorGenerator>(
    config: WorldConfig<G>,
    coord: SectorCoord,
) -> Result<PreparedSector, SectorFault> {
    prepare_cell(config, coord, None)
}

/// [`prepare_sector`] for a cell that may hold a frozen record.
///
/// The one place the record rule is decided: a visited cell's record is the
/// whole cell, its cluster types, planetoids, clouds and bodies, so the generator is
/// not asked for it; a never-visited cell's arrivals join its generated
/// bodies. Each frozen rock is prepared from its record: its pristine
/// geometry, and for a carved one the surface its field meshes to. A held
/// ship or station thaws from the descriptor its record keeps.
///
/// # Errors
///
/// For a cell with no visited record: whatever [`generate_sector`] refuses,
/// and [`SectorFault::DuplicateId`] for an arrival, or a ship docked in one,
/// under the id of a body the description places.
pub(crate) fn prepare_cell<G: SectorGenerator>(
    config: WorldConfig<G>,
    coord: SectorCoord,
    record: Option<Arc<FrozenSector>>,
) -> Result<PreparedSector, SectorFault> {
    let _job = info_span!("nova_world::prepare_sector", cell = %coord).entered();
    let thaw = |bodies: Vec<FrozenBody>| {
        info_span!("nova_world::prepare_frozen_bodies").in_scope(|| {
            bodies
                .into_iter()
                .map(PreparedFrozenBody::prepare)
                .collect::<Vec<_>>()
        })
    };
    let prepare_planets = |planets: Vec<SectorPlanet>| {
        info_span!("nova_world::prepare_planets").in_scope(|| {
            planets
                .into_iter()
                .map(|body| PreparedSectorPlanet {
                    surface: prepare_planet_lod(body.config.clone(), PlanetLodTier::Far),
                    body,
                })
                .collect()
        })
    };
    let record = record.map(Arc::unwrap_or_clone);
    let arrivals = match record {
        Some(FrozenSector::Visited(sector)) => {
            let (cluster_types, planets, clouds, bodies) = sector.into_parts();
            return Ok(PreparedSector {
                coord,
                cluster_types,
                planets: prepare_planets(planets),
                clouds,
                bodies: PreparedBodies::Thawed(thaw(bodies)),
            });
        }
        Some(FrozenSector::Arrivals(bodies)) => bodies,
        None => Vec::new(),
    };
    let description = generate_sector(&config, coord)?;
    // Nothing mints an id in a cell before its first generation, so an
    // arrival under a generated id is a fault; spawning both would stand
    // two bodies one id names.
    if !arrivals.is_empty() {
        let generated: BTreeSet<String> = description
            .object_ids()
            .iter()
            .map(ToString::to_string)
            .collect();
        if let Some(id) = with_docked(&arrivals)
            .filter_map(FrozenBody::id)
            .find(|id| generated.contains(*id))
        {
            return Err(SectorFault::DuplicateId { id: id.to_string() });
        }
    }
    let SectorDescription {
        coord,
        cluster_types,
        asteroids,
        planets,
        ships,
        stations,
        canisters,
        clouds,
    } = description;
    let arrivals = thaw(arrivals);
    let rocks = info_span!("nova_world::prepare_asteroids").in_scope(|| {
        asteroids
            .into_iter()
            .map(|body| PreparedSectorAsteroid {
                geometry: prepare_streamed_asteroid_geometry(
                    body.seed(),
                    body.config.radius,
                    &body.config.kind,
                    &body.config.texture,
                ),
                body,
            })
            .collect()
    });
    Ok(PreparedSector {
        coord,
        cluster_types,
        planets: prepare_planets(planets),
        clouds,
        bodies: PreparedBodies::Fresh {
            rocks,
            ships,
            stations,
            canisters,
            arrivals,
        },
    })
}
