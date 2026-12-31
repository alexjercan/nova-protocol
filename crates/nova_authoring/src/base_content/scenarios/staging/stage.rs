//! What the practice levels are built from: the player's ship, the hulls,
//! rocks, worlds, buoys and lights of a place.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_input::prelude::InputSource;
use nova_scenario::prelude::*;
use nova_ship::prelude::*;

use super::{
    cast::{ID_TRAINER, TRAINER_GUN},
    PLAYER_SHIP,
};
use crate::{
    base_content::{
        research::T1_CORE,
        scenarios::SCATTER_SEED,
        sections::{
            torpedo_bay::LANCE_TORPEDO_SECTION_ID, BASIC_CONTROLLER_SECTION_ID,
            BASIC_THRUSTER_SECTION_ID, DOCKING_PORT_SECTION_ID, LIGHT_HULL_SECTION_ID,
            PDC_KINETIC_TURRET_SECTION_ID, REINFORCED_HULL_SECTION_ID,
        },
        ships,
    },
    scenario_helpers::prelude::*,
};

pub(crate) fn base(
    id: &str,
    name: &str,
    position: Meters3,
    rotation: Quat,
) -> BaseScenarioObjectConfig {
    BaseScenarioObjectConfig {
        id: id.to_string(),
        name: name.to_string(),
        position,
        rotation,
    }
}

/// The heading that points a nose down `way`.
pub(crate) fn facing(way: Vec3) -> Quat {
    Transform::IDENTITY.looking_to(way, Vec3::Y).rotation
}

/// The left mouse button and the right trigger: what fires a turret.
pub(crate) fn guns() -> Vec<InputSource> {
    vec![
        InputSource::Mouse(MouseButton::Left),
        InputSource::Gamepad(GamepadButton::RightTrigger2),
    ]
}

/// The keys the levels give a railgun and a torpedo bay: the ones a new part
/// comes with, so the key a message shows is the key that works.
pub(crate) fn rail_key() -> Vec<InputSource> {
    vec![KeyCode::KeyR.into(), GamepadButton::Select.into()]
}

pub(crate) fn tube_key() -> Vec<InputSource> {
    vec![KeyCode::KeyF.into(), GamepadButton::LeftTrigger.into()]
}

/// A flat plate that breaks up under a short burst.
pub(crate) fn plate(id: &'static str, name: &'static str, position: Meters3) -> Block {
    Block::new(
        id,
        name,
        LIGHT_HULL_SECTION_ID,
        IVec3::new(3, 3, 1),
        position,
    )
}

/// A [`plate`] with an engine on the middle of its near face: a hit there
/// defeats it, so no piece that drifted away has to be hunted down.
pub(crate) fn target(id: &'static str, name: &'static str, position: Meters3) -> Block {
    let mut target = plate(id, name, position);
    target.mounts.push((
        "engine",
        Vec3::new(1.0, 1.0, 1.0),
        BASIC_THRUSTER_SECTION_ID,
        SpaceshipSectionConfigPatch::default(),
    ));
    target
}

/// A block of armour round one engine. An unarmed hull is neutralized when it
/// loses its last thruster, so it is defeated when the engine dies, whatever is
/// left of the plate.
pub(crate) fn casket(
    id: &'static str,
    name: &'static str,
    size: IVec3,
    position: Meters3,
) -> Block {
    Block::new(id, name, REINFORCED_HULL_SECTION_ID, size, position)
        .part("engine", size / 2, BASIC_THRUSTER_SECTION_ID)
        .side(Allegiance::Enemy)
}

/// The start hulls with a mining beam in the bow.
const MINING_HULLS: [&str; 2] = [ships::MINING_TUG_SHIP_ID, ships::SALVAGE_HAULER_SHIP_ID];

/// The key a start hull's mining beam answers.
fn beam_key() -> Vec<InputSource> {
    vec![InputSource::Keyboard(KeyCode::KeyV)]
}

/// The player's ship as one level hands it over.
pub(crate) struct Pilot {
    pub(crate) name: &'static str,
    pub(crate) hull: &'static str,
    /// A hull no catalog holds, built for one level; it wears the look of
    /// `hull`.
    pub(crate) built: Option<ShipDesignSource>,
    pub(crate) helm: ShipCapabilities,
    pub(crate) position: Meters3,
    pub(crate) rotation: Quat,
    pub(crate) velocity: MetersPerSecond3,
    /// The sections that answer a key, by section id.
    pub(crate) keys: Vec<(&'static str, Vec<InputSource>)>,
    pub(crate) patches: Vec<(SectionId, SpaceshipSectionConfigPatch)>,
    pub(crate) hold: Vec<(&'static str, u32)>,
    pub(crate) credits: u32,
    pub(crate) docked_at: Option<GeneratedBodyId>,
}

impl Pilot {
    /// `hull` at rest at the origin, nose down the level, with `helm`.
    pub(crate) fn new(hull: &'static str, helm: ShipCapabilities) -> Self {
        Self {
            name: PLAYER_SHIP,
            hull,
            built: None,
            helm,
            position: Meters3::ZERO,
            rotation: Quat::IDENTITY,
            velocity: MetersPerSecond3::ZERO,
            // A mining beam with no key is a spawn error.
            keys: MINING_HULLS
                .contains(&hull)
                .then(|| (ships::MINING_TUG_EMITTER_ID, beam_key()))
                .into_iter()
                .collect(),
            patches: Vec::new(),
            hold: Vec::new(),
            credits: 0,
            docked_at: None,
        }
    }

    pub(crate) fn named(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }

    pub(crate) fn built(mut self, design: ShipDesignSource) -> Self {
        self.built = Some(design);
        self
    }

    pub(crate) fn standing(mut self, position: Meters3, way: Vec3) -> Self {
        self.position = position;
        self.rotation = facing(way);
        self
    }

    pub(crate) fn key(mut self, section: &'static str, sources: Vec<InputSource>) -> Self {
        self.keys.push((section, sources));
        self
    }

    pub(crate) fn patch(mut self, section: &str, patch: SpaceshipSectionConfigPatch) -> Self {
        self.patches.push(ships::on_section(section, patch));
        self
    }

    pub(crate) fn carry(mut self, item: &'static str, count: u32) -> Self {
        self.hold.push((item, count));
        self
    }

    pub(crate) fn docked_at(mut self, station: &str) -> Self {
        self.docked_at = Some(
            station
                .parse()
                .unwrap_or_else(|e| panic!("invalid generated station id '{station}': {e}")),
        );
        self
    }

    pub(crate) fn config(self) -> ScenarioObjectConfig {
        ScenarioObjectConfig {
            base: base(ID_TRAINER, self.name, self.position, self.rotation),
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                section_damage: default(),
                allegiance: Some(Allegiance::Player),
                controller: SpaceshipController::Player(PlayerControllerConfig {
                    input_mapping: self
                        .keys
                        .into_iter()
                        .map(|(section, sources)| (section.to_string(), sources))
                        .collect(),
                    docked_at: self.docked_at,
                }),
                capabilities: self.helm,
                look: ships::look(self.hull),
                design: self
                    .built
                    .unwrap_or_else(|| ships::patched_design(self.hull, self.patches)),
                initial_velocity: self.velocity,
                inventory: ShipInventoryStock::new(
                    self.hold
                        .into_iter()
                        .map(|(item, count)| (item.into(), count)),
                ),
                lootable: false,
                credits: self.credits,
            }),
        }
    }

    pub(crate) fn spawn(self) -> EventActionConfig {
        spawn_object(self.config())
    }
}

/// A catalog hull drifting at `velocity` on `side`. Nobody flies it unless
/// [`Hull::crewed`] says so.
pub(crate) struct Hull {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) design: &'static str,
    /// A hull no catalog holds, built for one level; it wears the look of
    /// `design` and takes no section patches.
    pub(crate) built: Option<ShipDesignSource>,
    pub(crate) side: Allegiance,
    pub(crate) position: Meters3,
    pub(crate) rotation: Quat,
    pub(crate) velocity: MetersPerSecond3,
    pub(crate) controller: SpaceshipController,
    pub(crate) patches: Vec<(SectionId, SpaceshipSectionConfigPatch)>,
    pub(crate) hold: Vec<(&'static str, u32)>,
    pub(crate) lootable: bool,
}

impl Hull {
    pub(crate) fn new(
        id: &'static str,
        name: &'static str,
        design: &'static str,
        position: Meters3,
    ) -> Self {
        Self {
            id,
            name,
            design,
            built: None,
            side: Allegiance::Neutral,
            position,
            rotation: Quat::IDENTITY,
            velocity: MetersPerSecond3::ZERO,
            controller: SpaceshipController::None,
            patches: Vec::new(),
            hold: Vec::new(),
            lootable: false,
        }
    }

    pub(crate) fn built(mut self, design: ShipDesignSource) -> Self {
        self.built = Some(design);
        self
    }

    pub(crate) fn side(mut self, side: Allegiance) -> Self {
        self.side = side;
        self
    }

    /// A crew aboard that goes nowhere: the hull keeps its own helm in a dock.
    pub(crate) fn crewed(mut self) -> Self {
        self.controller = SpaceshipController::AI(AIControllerConfig::default());
        self
    }

    pub(crate) fn patch(mut self, section: &str, patch: SpaceshipSectionConfigPatch) -> Self {
        self.patches.push(ships::on_section(section, patch));
        self
    }

    /// Nobody aboard: a docked player may take what it holds and strip it.
    pub(crate) fn derelict(mut self) -> Self {
        self.lootable = true;
        self
    }

    pub(crate) fn carry(mut self, item: &'static str, count: u32) -> Self {
        self.hold.push((item, count));
        self
    }

    pub(crate) fn turned(mut self, rotation: Quat) -> Self {
        self.rotation = rotation;
        self
    }

    /// Under way down its own nose at `speed`.
    pub(crate) fn under_way(mut self, speed: f32) -> Self {
        self.velocity = MetersPerSecond3(self.rotation * Vec3::NEG_Z * speed);
        self
    }

    pub(crate) fn config(self) -> ScenarioObjectConfig {
        assert!(
            self.built.is_none() || self.patches.is_empty(),
            "'{}' is built for its level: author the section, not a patch",
            self.id
        );
        ScenarioObjectConfig {
            base: base(self.id, self.name, self.position, self.rotation),
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                allegiance: Some(self.side),
                controller: self.controller,
                design: self
                    .built
                    .unwrap_or_else(|| ships::patched_design(self.design, self.patches)),
                look: ships::look(self.design),
                initial_velocity: self.velocity,
                inventory: ShipInventoryStock::new(
                    self.hold
                        .into_iter()
                        .map(|(item, count)| (item.into(), count)),
                ),
                lootable: self.lootable,
                ..Default::default()
            }),
        }
    }

    pub(crate) fn spawn(self) -> EventActionConfig {
        spawn_object(self.config())
    }
}

/// How far a drone may stray from where it spawned.
const DRONE_LEASH: Meters = Meters(3_500.0);
/// Every section of a drone starts at this health: a few rounds of the
/// shared PDC. A drone is a target that moves and answers, not a duel; a
/// burst that connects anywhere takes pieces off it, and the first hit on its
/// mount or its bridge ends it.
const DRONE_SECTION_HEALTH: f32 = 24.0;

/// A drone's gun holds this many rounds and never reloads: a second and a
/// half of fire, enough to put tracers past the player and teach that the
/// range shoots back, and too little to threaten an armoured trainer even if
/// every round lands.
const DRONE_MAGAZINE: u32 = 150;

/// One dormant drone: the same picket the player flies, under AI, spawned
/// NEUTRAL and handicapped for a first fight.
///
/// Neutral is the dormancy. The AI runs its passive routine and never
/// acquires, because acquisition only looks at hostile contacts. The live
/// beat flips the allegiance and the same pilot starts fighting - no
/// controller swap, no second spawn. The handicap is a spawn patch on every
/// section, so the catalog picket the player flies is untouched.
pub(crate) fn drone(id: &str, name: &str, position: Meters3) -> ScenarioObjectConfig {
    let section_patches = ships::picket_section_ids().into_iter().map(|section| {
        let kind = (section == TRAINER_GUN).then(|| {
            SectionKindPatch::Turret(TurretSectionConfigPatch {
                ammunition: Some(AmmoCapacity::Limited(DRONE_MAGAZINE)),
                ..Default::default()
            })
        });
        ships::on_section(
            &section,
            SpaceshipSectionConfigPatch {
                config: SectionConfigPatch {
                    health: Some(DRONE_SECTION_HEALTH),
                    kind,
                },
                ..Default::default()
            },
        )
    });
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            allegiance: Some(Allegiance::Neutral),
            controller: SpaceshipController::AI(AIControllerConfig {
                leash: Some(DRONE_LEASH),
                ..Default::default()
            }),
            design: ships::patched_design(ships::TRAINING_PICKET_SHIP_ID, section_patches),
            look: ships::look(ships::TRAINING_PICKET_SHIP_ID),
            lootable: false,
            inventory: ShipInventoryStock::new([]),
            credits: 2_000,
            ..Default::default()
        }),
    }
}

/// A block of plate, `size` cells big, with `parts` in the place of some of
/// its cells: a wall, a target, a gun emplacement. Cells count from the low
/// corner. Nobody flies it unless `controller` says so.
pub(crate) struct Block {
    pub(crate) id: String,
    pub(crate) name: &'static str,
    pub(crate) prototype: &'static str,
    pub(crate) size: IVec3,
    /// More plate on the same body: the low corner cell of each box, counted
    /// from the low corner of the block, and its size.
    pub(crate) boxes: Vec<(IVec3, IVec3)>,
    pub(crate) parts: Vec<(&'static str, IVec3, &'static str)>,
    /// Sections outside the block, by their offset from its low corner cell:
    /// id, offset, prototype and patch.
    pub(crate) mounts: Vec<(
        &'static str,
        Vec3,
        &'static str,
        SpaceshipSectionConfigPatch,
    )>,
    pub(crate) side: Option<Allegiance>,
    pub(crate) controller: SpaceshipController,
    /// A station: it goes back to its place after a bump.
    pub(crate) moored: bool,
    pub(crate) position: Meters3,
    pub(crate) rotation: Quat,
}

impl Block {
    pub(crate) fn new(
        id: impl Into<String>,
        name: &'static str,
        prototype: &'static str,
        size: IVec3,
        position: Meters3,
    ) -> Self {
        Self {
            id: id.into(),
            name,
            prototype,
            size,
            boxes: Vec::new(),
            parts: Vec::new(),
            mounts: Vec::new(),
            side: None,
            controller: SpaceshipController::None,
            moored: false,
            position,
            rotation: Quat::IDENTITY,
        }
    }

    pub(crate) fn turned(mut self, rotation: Quat) -> Self {
        self.rotation = rotation;
        self
    }

    pub(crate) fn side(mut self, side: Allegiance) -> Self {
        self.side = Some(side);
        self
    }

    /// Make the block a neutral station, with a flight computer in its cell
    /// `cell` and a docking port on the far face of that column. A bump moves a
    /// loose block for good; a station rides back to its place.
    pub(crate) fn moored(mut self, cell: IVec3) -> Self {
        self.moored = true;
        self.mounts.push((
            "port",
            cell.with_z(0).as_vec3() + Vec3::NEG_Z,
            DOCKING_PORT_SECTION_ID,
            SpaceshipSectionConfigPatch::default(),
        ));
        self.part("computer", cell, BASIC_CONTROLLER_SECTION_ID)
    }

    /// Join a box of `size` cells to the block, its low corner at `low`. Two
    /// blocks that touch push each other away; one body holds together.
    pub(crate) fn joined(mut self, low: IVec3, size: IVec3) -> Self {
        self.boxes.push((low, size));
        self
    }

    /// Put the section `prototype` in the block's cell `cell`.
    pub(crate) fn part(mut self, id: &'static str, cell: IVec3, prototype: &'static str) -> Self {
        self.parts.push((id, cell, prototype));
        self
    }

    /// Stand a turret with a config patch on the top face of the block's cell.
    /// Its socket is a quarter cell off its centre.
    pub(crate) fn patched_gun(
        mut self,
        id: &'static str,
        cell: IVec3,
        patch: SpaceshipSectionConfigPatch,
    ) -> Self {
        self.mounts.push((
            id,
            cell.as_vec3() + Vec3::Y * 0.75,
            PDC_KINETIC_TURRET_SECTION_ID,
            patch,
        ));
        self
    }

    /// Put a torpedo tube with its own warhead in front of the block's cell
    /// `cell`. A tube is two cells long.
    pub(crate) fn patched_tube(
        mut self,
        id: &'static str,
        cell: IVec3,
        patch: SpaceshipSectionConfigPatch,
    ) -> Self {
        self.mounts.push((
            id,
            cell.as_vec3() + Vec3::NEG_Z * 1.5,
            LANCE_TORPEDO_SECTION_ID,
            patch,
        ));
        self
    }

    pub(crate) fn flown_by(mut self, pilot: AIControllerConfig) -> Self {
        self.controller = SpaceshipController::AI(pilot);
        self
    }

    pub(crate) fn spawn(self) -> EventActionConfig {
        // The grid stays whole: a half-cell offset would break the joints.
        let middle = (self.size - IVec3::ONE) / 2;
        let section = |id: String, position: Vec3, prototype: &str| SpaceshipSectionConfig {
            id,
            position: position - middle.as_vec3(),
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype(prototype),
        };
        let mut sections = Vec::new();
        for (low, size) in std::iter::once((IVec3::ZERO, self.size)).chain(self.boxes) {
            for x in 0..size.x {
                for y in 0..size.y {
                    for z in 0..size.z {
                        let cell = low + IVec3::new(x, y, z);
                        let part = self.parts.iter().find(|(_, at, _)| *at == cell);
                        sections.push(match part {
                            Some((id, _, prototype)) => {
                                section((*id).to_string(), cell.as_vec3(), prototype)
                            }
                            None => section(
                                format!("cell_{}_{}_{}", cell.x, cell.y, cell.z),
                                cell.as_vec3(),
                                self.prototype,
                            ),
                        });
                    }
                }
            }
        }
        for (id, position, prototype, patch) in &self.mounts {
            let mut mount = section((*id).to_string(), *position, prototype);
            if let SectionSource::Prototype { patch: own, .. } = &mut mount.source {
                *own = patch.config.clone();
            }
            sections.push(mount);
        }
        let kind = if self.moored {
            ScenarioObjectKind::Station(StationConfig {
                market: None,
                design: StationDesignSource::Inline(StationDesign {
                    hull: ShipDesign {
                        sections,
                        ..Default::default()
                    },
                    research: vec![T1_CORE.into()],
                }),
                look: ShipLook::default(),
                advancement: 0.0,
                inventory: ShipInventoryStock::new([]),
                credits: 0,
                allegiance: Allegiance::Neutral,
                derelict: false,
                initial_velocity: MetersPerSecond3::ZERO,
            })
        } else {
            ScenarioObjectKind::Spaceship(SpaceshipConfig {
                allegiance: self.side,
                controller: self.controller,
                design: ships::inline_design(sections),
                inventory: ShipInventoryStock::new([]),
                ..Default::default()
            })
        };
        spawn_object(ScenarioObjectConfig {
            base: base(&self.id, self.name, self.position, self.rotation),
            kind,
        })
    }
}

/// A filter on one text field of the event, such as the `item` of a cargo
/// event or the `section` of a component lock.
pub(crate) fn field_is(field: &str, value: &str) -> EventFilterConfig {
    let term = |factor| VariableExpressionNode::new_term(VariableTermNode::new_factor(factor));
    EventFilterConfig::Expression(ExpressionFilterConfig(VariableConditionNode::new_equals(
        term(VariableFactorNode::new_event_field(field)),
        term(VariableFactorNode::new_literal(VariableLiteral::String(
            value.to_string(),
        ))),
    )))
}

/// A buoy that marks a place and is no gate.
pub(crate) fn buoy(id: &str, label: &str, color: Color, position: Meters3) -> EventActionConfig {
    spawn_object(ScenarioObjectConfig {
        base: base(id, label, position, Quat::IDENTITY),
        kind: ScenarioObjectKind::Beacon(BeaconConfig {
            label: label.to_string(),
            radius: Meters(20.0),
            color,
            area_radius: None,
            lock_signature: None,
        }),
    })
}

/// An invisible volume that reports who enters and who leaves it.
pub(crate) fn area(id: &str, position: Meters3, radius: f32) -> EventActionConfig {
    EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
        id: id.to_string(),
        name: id.to_string(),
        position,
        rotation: Quat::IDENTITY,
        radius: Meters(radius),
    })
}

/// A world of the level's sky: a place to be near, and a well when `mass` is
/// large enough to reach the player.
pub(crate) fn world(
    id: &str,
    name: &str,
    kind: PlanetType,
    seed: u32,
    radius: f32,
    mass: f32,
    position: Meters3,
) -> EventActionConfig {
    spawn_object(ScenarioObjectConfig {
        base: base(id, name, position, Quat::IDENTITY),
        kind: ScenarioObjectKind::Planet(PlanetConfig::new(kind, Meters(radius), seed, mass)),
    })
}

/// The rock a field or a lone body is made of.
#[derive(Clone, Copy)]
pub(crate) enum RockType {
    Stone,
    Metal,
    Ice,
    Carbon,
}

impl RockType {
    fn design(self) -> (&'static str, &'static str) {
        match self {
            Self::Stone => ("base/rock", KIND_ROCK),
            Self::Metal => ("base/metal", KIND_METAL),
            Self::Ice => ("base/ice", KIND_ICE),
            Self::Carbon => ("base/carbon", KIND_CARBON),
        }
    }

    fn config(self, texture: &AssetRef<Image>, radius: f32, seed: Option<u32>) -> AsteroidConfig {
        let (design, kind) = self.design();
        AsteroidConfig {
            design: design.into(),
            kind: kind.into(),
            destroy_sound: Some(AssetRef::from("self://sounds/destroy_rock.wav")),
            radius: Meters(radius),
            texture: texture.clone(),
            initial_velocity: MetersPerSecond3::ZERO,
            seed,
            lock_signature: None,
        }
    }
}

/// One rock, at rest. No point of it is further than `reach` meters from
/// `position`: the authored radius of a rock is only a share of its size.
pub(crate) fn rock(
    texture: &AssetRef<Image>,
    id: &str,
    rock: RockType,
    reach: f32,
    seed: u32,
    position: Meters3,
) -> EventActionConfig {
    spawn_object(ScenarioObjectConfig {
        base: base(id, "Asteroid", position, Quat::IDENTITY),
        kind: ScenarioObjectKind::Asteroid(rock.config(
            texture,
            reach / ASTEROID_GEOMETRIC_FACTOR_MAX,
            Some(seed),
        )),
    })
}

/// A field of `count` rocks of one kind with their centres in the box
/// `min..max`. `radius` is the authored one: a rock reaches up to
/// [`ASTEROID_GEOMETRIC_FACTOR_MAX`] times as far.
pub(crate) fn field(
    texture: &AssetRef<Image>,
    prefix: &str,
    rock: RockType,
    count: u32,
    radius: (f32, f32),
    min: Meters3,
    max: Meters3,
) -> EventActionConfig {
    let (design, kind) = rock.design();
    // The prefix salts the seed, so two fields of one level differ.
    let salt = prefix
        .bytes()
        .fold(0_u64, |salt, byte| salt.rotate_left(7) ^ u64::from(byte));
    EventActionConfig::ScatterObjects(ScatterObjectsConfig {
        id_prefix: prefix.to_string(),
        count,
        // A `.nova` integer is signed, so the top bits stay clear.
        seed: (SCATTER_SEED ^ salt) & u64::from(u32::MAX),
        region: ScatterRegion::Box { min, max },
        template: ScenarioObjectConfig {
            base: base(prefix, "Asteroid", Meters3::ZERO, Quat::IDENTITY),
            kind: ScenarioObjectKind::Asteroid(rock.config(texture, radius.0, None)),
        },
        asteroid_radius: Some((Meters(radius.0), Meters(radius.1))),
        asteroid_designs: vec![(design.into(), kind.into(), 1)],
        min_separation: Some(Meters(radius.1 * 6.0)),
    })
}

/// The colours of a level's key light.
pub(crate) const NOON: Srgba = Srgba::new(1.0, 0.96, 0.90, 1.0);
pub(crate) const DUSK: Srgba = Srgba::new(1.0, 0.72, 0.46, 1.0);
pub(crate) const COLD: Srgba = Srgba::new(0.74, 0.88, 1.0, 1.0);

/// The level's light: the standard rig turned `degrees` about the vertical,
/// with a key light of the colour `sun`.
pub(crate) fn light(
    prefix: &str,
    target: Meters3,
    degrees: f32,
    sun: Srgba,
) -> Vec<EventActionConfig> {
    let turn = Quat::from_rotation_y(degrees.to_radians());
    ThreePointRig::around(prefix, target, 25.0)
        .objects()
        .into_iter()
        .map(|mut object| {
            object.base.position = target + Meters3(turn * (object.base.position - target).get());
            object.base.rotation = turn * object.base.rotation;
            if let ScenarioObjectKind::Light(LightConfig::Directional { color, shadows, .. }) =
                &mut object.kind
            {
                // The key is the one light of the rig that casts shadows.
                if *shadows {
                    *color = Color::Srgba(sun);
                }
            }
            spawn_object(object)
        })
        .collect()
}
