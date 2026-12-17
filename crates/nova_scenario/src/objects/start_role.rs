//! The START ROLE content kind: one New Game start a player picks.
//!
//! A role names a catalog hull and a kit: the credits and the items the ship
//! starts with, and its charter ([`RoleGoal`]): a finite chain of steps,
//! each a predicate over facts the world save already carries and a reward
//! the player collects with a hand-in. A met charter ends nothing; the open
//! world plays on. It is authored once per role as a
//! [`StartRole`] and read through [`GameStartRoles`]. The lint
//! (`lint_start_role`) refuses a hull no visible ship design carries, a hull
//! with no cargo intake or with an intake where a berthed ship parks, a hull
//! section above advancement 0, an unknown kit item, a kit the hull's hold
//! cannot carry, a goal with no step, a zero count or a zero reward, and a
//! research grant of an unknown node, of the root or listed twice.
//!
//! New Game's Create and Load insert the [`OpenWorldSession`]: the seed and
//! the role the player picked. The `SpawnStartRole` action reads it and
//! spawns the role's hull, bound by [`start_role_bindings`].

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_events::prelude::{GeneratedBodyId, Meters3, SectorCoord, OWNED_HULL_STEM};
use nova_gameplay::prelude::{
    CargoDesign, GameJobDesigns, GoalLine, GoalProgress, GoalStep, GoalStepDesignId, Job,
    JobDesignId, JobKind, ResearchNodeDesignId, RoleIconType, SectionClass, ShipInventoryStock,
};
use nova_input::prelude::InputSource;
use nova_ship::prelude::{section_default_bindings, MINING_KEYS};

use crate::objects::{
    ship_design::prelude::{ResolvedShipDesign, ShipDesignId},
    spaceship::prelude::SectionId,
};

/// Glob-import surface for the start role content kind.
pub mod prelude {
    pub use super::{
        goal_progress, section_start_bindings, start_role_bindings, GameStartRoles, GoalFacts,
        OpenWorldSession, OwnedHullIdAllocator, RoleGoal, RoleGoalStep, StartKit, StartRole,
        StartRoleDesignId, StartRoleDifficultyType, StartingStation, StationBerth,
        StationBerthType,
    };
}

/// Mints the permanent [`GeneratedBodyId`] of a player hull that has none,
/// under [`OWNED_HULL_STEM`]: the start ship's, once at New Game. Every
/// other hull of your own was generated with its cell and keeps that id.
/// Within one world the counter only grows, so an id a job, lock, mark,
/// worker or frozen record still holds is never minted again. New Game's
/// Create starts it at zero before the start ship mints. A saved world
/// stores [`Self::next_unminted`], and loading it puts back
/// [`Self::restored`] before any mint.
#[derive(Resource, Default, Debug)]
pub struct OwnedHullIdAllocator(u32);

impl OwnedHullIdAllocator {
    /// A new id in the cell `origin`, or `None` when every `u32` index was
    /// minted: the index after the last could not be saved as the next.
    pub fn mint(&mut self, origin: SectorCoord) -> Option<GeneratedBodyId> {
        let index = self.0;
        self.0 = self.0.checked_add(1)?;
        Some(GeneratedBodyId::new(origin, OWNED_HULL_STEM, index))
    }

    /// The index the next [`Self::mint`] takes. Every minted index is below
    /// it; at `u32::MAX` no mint is left.
    pub fn next_unminted(&self) -> u32 {
        self.0
    }

    /// The counter of a loaded world: `saved_next`, the
    /// [`Self::next_unminted`] it stored.
    pub fn restored(saved_next: u32) -> Self {
        Self(saved_next)
    }
}

/// The world and the start the player asked for on the New Game screen.
///
/// Inserted by the menu's Create and by Load, for a scenario whose world is
/// `Generated((seed: None))`. It stays for the whole run, so a Retry streams
/// the same world again and spawns the same start. A new New Game replaces
/// it.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct OpenWorldSession {
    /// The world seed every sector is generated from.
    pub seed: u32,
    /// The start role the player ship spawns as.
    pub role: StartRoleDesignId,
    /// The allied station the player starts docked at.
    pub start: StartingStation,
}

impl OpenWorldSession {
    /// Whether the generated station `id` is the one the player started
    /// docked at: the one station that posts starter jobs.
    #[must_use]
    pub fn is_starting_station(&self, id: &GeneratedBodyId) -> bool {
        self.start.id == *id
    }
}

/// The station the player starts docked at: the living station nearest the
/// seed's origin whose civilization's seeded relation is Ally.
///
/// World generation picks it once per seed (`starting_station` in
/// `nova_world_base`) and refuses a seed with no such station; the world save
/// carries it so a Load and the jobs board read the same station.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StartingStation {
    /// The station's generated body id, the id its `EntityId` carries.
    pub id: GeneratedBodyId,
    /// The station's world position, in metres.
    pub position: Meters3,
    /// Where the player ship spawns before it berths: in the station's open
    /// space, clear of its cluster.
    pub spawn: Meters3,
}

/// A player ship that still has to berth at a station and dock there.
///
/// `SpawnStartRole` inserts it on a ship it spawns fresh, never on one a
/// Load thaws; an answered rescue call inserts it on the rescued ship.
/// `nova_world_base` berths and docks the ship once the station stands and
/// removes it when the ship is docked. A world save keeps it with the
/// player's controls, so a ship saved before its berth berths after the Load,
/// and a rescued ship keeps the frames it had left.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct StationBerth {
    /// The station to dock at.
    pub station: GeneratedBodyId,
    /// Why the ship berths there.
    pub purpose: StationBerthType,
}

/// Why a [`StationBerth`] ship berths at its station.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StationBerthType {
    /// The fresh start-role ship at the starting station. It waits for the
    /// station as long as the station takes to stream in, and takes the
    /// berth the station's parked hulls left for it.
    Start,
    /// A rescued ship at the station that answered its call; the answer
    /// took the bill. It gives up, undocked, when it is not docked after
    /// `frames_left` more frames in which the game clock runs.
    Rescue {
        /// Running game frames left before the ship gives up.
        frames_left: u32,
    },
}

/// The input bindings a start role's hull, or a hull bought at a station,
/// spawns with.
///
/// Every weapon and mining section takes its [`section_default_bindings`]:
/// turrets the left mouse and the right pad trigger, torpedo bays `F` and the
/// left bumper, railguns `R` and View. The first mining emitter takes `V` and
/// the right pad trigger, and each later one the next of [`MINING_KEYS`],
/// since one press must deploy one emitter. No other section is bound: the
/// flight computer drives the thrusters.
///
/// # Panics
///
/// On a hull with more mining emitters than [`MINING_KEYS`]: the spawn
/// refuses two emitters on one key, and a generated hull carries at most two.
pub fn start_role_bindings(hull: &ResolvedShipDesign) -> BTreeMap<SectionId, Vec<InputSource>> {
    section_start_bindings(
        hull.sections
            .iter()
            .map(|section| (section.id.as_str(), section.config.kind.class())),
    )
}

/// [`start_role_bindings`] over `(section id, class)` pairs in design order:
/// the bindings a hull takes when the player takes control of it by a
/// Switch, read off its placed sections.
///
/// # Panics
///
/// As [`start_role_bindings`].
pub fn section_start_bindings<'a>(
    sections: impl IntoIterator<Item = (&'a str, SectionClass)>,
) -> BTreeMap<SectionId, Vec<InputSource>> {
    let mut mining_taken = Vec::new();
    sections
        .into_iter()
        .filter_map(|(id, class)| {
            match class {
                SectionClass::Turret
                | SectionClass::Torpedo
                | SectionClass::Railgun
                | SectionClass::Mining => {}
                SectionClass::Hull
                | SectionClass::Thruster
                | SectionClass::Controller
                | SectionClass::Docking
                | SectionClass::CargoIntake => return None,
            }
            let Some(sources) = section_default_bindings(class, &mining_taken) else {
                panic!(
                    "start_role_bindings: emitter '{id}' is past the {} mining keys",
                    MINING_KEYS.len()
                );
            };
            if class == SectionClass::Mining {
                mining_taken.extend(sources.iter().copied());
            }
            Some((id.to_string(), sources))
        })
        .collect()
}

/// The id a start role is referenced by.
///
/// A `DesignId`: an authored catalog identifier, resolved against
/// [`GameStartRoles`]. Serialized as the bare id string, so authored RON
/// writes `id: "base/industrial"`. An id no loaded role carries resolves to
/// nothing; nothing maps it to another role.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct StartRoleDesignId(String);

impl StartRoleDesignId {
    /// The id as authored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for StartRoleDesignId {
    fn from(id: &str) -> Self {
        Self(id.to_string())
    }
}

impl std::fmt::Display for StartRoleDesignId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// One New Game start: the hull the player flies, the kit it starts with and
/// its charter.
///
/// Every field but `cargo` is required. A hull no visible ship design
/// carries, a hull with no cargo intake or with an intake where a berthed
/// ship parks, an unknown style, an unknown kit item, a kit heavier than the
/// hull's hold, a goal with no step, a zero count or a zero reward, and a
/// research grant of an unknown node, of the root or listed twice are
/// refused at lint and load, see `lint_start_role`.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StartRole {
    /// The id the role is picked by.
    pub id: StartRoleDesignId,
    /// The name a picker shows.
    pub name: String,
    /// The shape a picker and the Load list draw beside the name.
    pub icon: RoleIconType,
    /// The stars the New Game role list rates the role at.
    pub difficulty: StartRoleDifficultyType,
    /// How the role plays, for a reader.
    pub about: String,
    /// The catalog ship design the player starts in.
    pub hull: ShipDesignId,
    /// The style the start ship wears. A hull names no style of its own.
    pub style: String,
    /// What the ship starts with.
    pub kit: StartKit,
    /// Optional ranged or weighted cargo table rolled at New Game instead of
    /// the exact `kit`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub cargo: Option<CargoDesign>,
    /// The role's charter: a finite chain of steps.
    pub goal: RoleGoal,
    /// The research nodes the player holds from the New Game on, each
    /// alone: a grant is not done research and holds none of the node's
    /// prerequisites. Empty for a role with no grant. A grant of a node
    /// the research tree does not hold, of its root, or listed twice is
    /// refused at lint.
    pub research_grants: Vec<ResearchNodeDesignId>,
    /// Background text for the role.
    pub lore: String,
}

/// How much experience a start role takes to complete its charter, as the
/// New Game role list rates it: filled stars out of
/// [`MAX_STARS`](Self::MAX_STARS). Closed, because the list draws a fixed
/// column of three slots. Only the list reads it; it changes no kit, goal or
/// balance value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum StartRoleDifficultyType {
    /// One star.
    One,
    /// Two stars.
    Two,
    /// Three stars.
    Three,
}

impl StartRoleDifficultyType {
    /// The slots every rating is drawn in.
    pub const MAX_STARS: u32 = 3;

    /// The filled stars of this rating.
    pub fn stars(self) -> u32 {
        match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Three => 3,
        }
    }

    /// The rating of `stars` filled stars, or `None` outside `1..=3`.
    pub fn from_stars(stars: u32) -> Option<Self> {
        match stars {
            1 => Some(Self::One),
            2 => Some(Self::Two),
            3 => Some(Self::Three),
            _ => None,
        }
    }
}

/// The role's charter: the heading the New Game role step, the Jobs pane
/// and the Load screen show, and its steps in order. Each step, once its
/// line is met, waits for a hand-in in the Jobs pane, from anywhere, that
/// pays its reward; the next step is then the current one. The last paid
/// step stamps the goal met and changes nothing else; play goes on.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RoleGoal {
    /// The heading, for a reader.
    pub title: String,
    /// The steps in the order they are handed in. At least one.
    pub steps: Vec<RoleGoalStep>,
}

/// One charter step, evaluated against an exact authored job definition.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RoleGoalStep {
    /// The step's id, unique in its goal: a save records a paid step by it,
    /// so a step keeps its paid stamp when steps are inserted or reordered.
    pub id: GoalStepDesignId,
    /// Job definition that supplies the predicate and reward formula.
    pub job: JobDesignId,
    /// Required number of hand-ins or milestone units.
    pub count: u32,
}

/// The saved and live facts used to evaluate a charter.
pub struct GoalFacts<'a> {
    /// Jobs in hand-in order, including jobs without catalog credit.
    pub completed: &'a [Job],
    /// Stations currently owned, including stations in frozen sectors.
    pub owned_stations: u64,
    /// Merged definitions referenced by the charter.
    pub designs: &'a GameJobDesigns,
    /// Saved player and fleet takedowns.
    pub hulls_taken: u64,
}

/// Derive each charter line and the payout of each met step.
pub fn goal_progress(role: &str, goal: &RoleGoal, facts: &GoalFacts<'_>) -> GoalProgress {
    GoalProgress {
        role: role.to_string(),
        title: goal.title.clone(),
        steps: goal
            .steps
            .iter()
            .map(|step| {
                let design = facts
                    .designs
                    .get(&step.job)
                    .unwrap_or_else(|| panic!("start role '{role}': unknown job '{}'", step.job));
                let (have, last) = match design.kind {
                    JobKind::OwnStation => (facts.owned_stations, None),
                    JobKind::RaidShips => (facts.hulls_taken, None),
                    _ => {
                        let mut have = 0;
                        let mut threshold_job = None;
                        for job in facts
                            .completed
                            .iter()
                            .filter(|job| job.job_id.as_ref() == Some(&step.job))
                        {
                            have += 1;
                            if have == u64::from(step.count) {
                                threshold_job = Some(job);
                            }
                        }
                        (have, threshold_job)
                    }
                };
                let line = GoalLine::new(&design.name, have, u64::from(step.count));
                let reward_cr = if line.is_met() {
                    let mut vars = last.map_or_else(Job::empty_reward_facts, Job::reward_facts);
                    vars.extend([
                        ("count", f64::from(step.count)),
                        ("owned_stations", facts.owned_stations as f64),
                        ("hulls_taken", facts.hulls_taken as f64),
                    ]);
                    design.reward(&vars).unwrap_or_else(|error| {
                        panic!("start role '{role}', job '{}': {error}", step.job)
                    })
                } else {
                    0
                };
                GoalStep {
                    id: step.id.clone(),
                    line,
                    reward_cr,
                }
            })
            .collect(),
    }
}

/// What a start role's ship starts with.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StartKit {
    /// The credits the ship starts with.
    pub credits: u32,
    /// The items the ship's hold starts with. Must fit the hull's hold.
    pub stock: ShipInventoryStock,
}

/// The loaded start role catalog: every [`StartRole`] the enabled mods
/// registered, in merge order. Filled by the mod merge (`nova_assets`'s
/// `register_bundles`) and read through
/// [`get_role`](GameStartRoles::get_role).
#[derive(Resource, Clone, Debug, Deref, DerefMut, Default)]
pub struct GameStartRoles(pub Vec<StartRole>);

impl GameStartRoles {
    /// The role `id` names, or `None` if nothing authored it.
    pub fn get_role(&self, id: &StartRoleDesignId) -> Option<&StartRole> {
        self.0.iter().find(|role| role.id == *id)
    }
}

#[cfg(test)]
mod tests {
    use nova_events::prelude::Meters;
    use nova_ship::prelude::{
        BaseSectionConfig, HullSectionConfig, MiningSectionConfig, RailgunSectionConfig,
        SectionConfig, SectionKind, ThrusterSectionConfig, TorpedoSectionConfig,
        TurretSectionConfig,
    };

    use super::*;
    use crate::objects::ship_design::prelude::ResolvedSection;

    fn section(id: &str, kind: SectionKind) -> ResolvedSection {
        ResolvedSection {
            id: id.to_string(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            config: SectionConfig {
                base: BaseSectionConfig {
                    id: id.to_string(),
                    ..default()
                },
                kind,
            },
        }
    }

    fn emitter() -> SectionKind {
        SectionKind::Mining(MiningSectionConfig {
            render_mesh: default(),
            render_mesh_transform: None,
            pulse_sound: default(),
            refusal_sound: default(),
            door_open_sound: default(),
            door_close_sound: default(),
            reach: Meters(100.0),
            pulse_interval_seconds: 1.0,
            carve_radius_cells: 1.5,
        })
    }

    /// A start hull binds each weapon class on its own key and pad button,
    /// the first mining emitter on `V` and the pad trigger, a later emitter
    /// on the next key alone, and leaves plating and drives unbound.
    #[test]
    fn a_start_hull_binds_each_weapon_class_and_each_emitter_on_its_own_sources() {
        let hull = ResolvedShipDesign {
            sections: vec![
                section("plate", SectionKind::Hull(HullSectionConfig::default())),
                section(
                    "drive",
                    SectionKind::Thruster(ThrusterSectionConfig::default()),
                ),
                section("pdc", SectionKind::Turret(TurretSectionConfig::default())),
                section(
                    "spinal",
                    SectionKind::Railgun(RailgunSectionConfig::default()),
                ),
                section("bay", SectionKind::Torpedo(TorpedoSectionConfig::default())),
                section("beam", emitter()),
                section("beam_two", emitter()),
            ],
            ..default()
        };

        let bindings = start_role_bindings(&hull);

        assert_eq!(
            bindings,
            BTreeMap::from([
                (
                    "pdc".to_string(),
                    vec![
                        InputSource::Mouse(MouseButton::Left),
                        InputSource::Gamepad(GamepadButton::RightTrigger2),
                    ],
                ),
                (
                    "spinal".to_string(),
                    vec![
                        InputSource::Keyboard(KeyCode::KeyR),
                        InputSource::Gamepad(GamepadButton::Select),
                    ],
                ),
                (
                    "bay".to_string(),
                    vec![
                        InputSource::Keyboard(KeyCode::KeyF),
                        InputSource::Gamepad(GamepadButton::LeftTrigger),
                    ],
                ),
                (
                    "beam".to_string(),
                    vec![
                        InputSource::Keyboard(KeyCode::KeyV),
                        InputSource::Gamepad(GamepadButton::RightTrigger2),
                    ],
                ),
                (
                    "beam_two".to_string(),
                    vec![InputSource::Keyboard(KeyCode::KeyB)]
                ),
            ])
        );
    }
}
