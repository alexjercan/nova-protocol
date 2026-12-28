//! The open world's civilizations: seeded identities whose influence overlaps
//! in 3D and says which of them a place's ships could come from.
//!
//! One civilization stands at each node of a coarse jittered lattice. Its
//! identity, name, living or extinct status, advancement and fleet-role
//! preference are a function of the world seed and the node alone, so the
//! same world has the same civilizations in any visit order. Influence falls
//! smoothly with 3D distance and reaches zero only at [`INFLUENCE_REACH`];
//! there is no territory border and no unclaimed pool.
//!
//! Advancement is a smoothstep of the centroid's distance from the world
//! origin, saturating at [`ADVANCEMENT_SATURATION`], with a seeded offset
//! scaled by the curve value: slow near the origin and fast far out, so the
//! space a new ship starts in fields many small hulls and size climbs with
//! distance.
//!
//! Two civilizations are neighbours when their centroids are closer than
//! [`RELATION_NEIGHBOUR_RADIUS`]; the seed draws one symmetric [`RelationType`]
//! per pair of living neighbours ([`CivilizationField::edge`]) and a
//! designated rival keeps every living civilization with a living neighbour
//! on at least one Enemy edge. The seed also draws each civilization's
//! relation toward the player ([`Civilization::relation`]), which the player's
//! events move (`nova_gameplay::civilization::CivilizationRelations`).
//!
//! PURE. The open world's ship planner reads it to pick each generated ship's
//! civilization and role, the relation systems read the neighbourhood, and
//! debug diagnostics read it too. The advancement curve and the relation
//! constants are decided; every other constant here is provisional until the
//! diagnostic maps are reviewed.

use nova_events::prelude::{Meters, Meters3};
use nova_gameplay::prelude::{CivilizationId, Fnv32, RelationType, SeedStream, ShipRoleType};
use nova_world::prelude::*;

use crate::{clusters::ramp, environment::Environment};

/// The spacing of the civilization lattice: one civilization per node. Each
/// multiple of it from the origin is one ring of civilizations.
pub(crate) const CIVILIZATION_LATTICE: Meters = Meters(240_000.0);

/// How far a centroid may move off its node on each axis, in either direction.
pub(crate) const CIVILIZATION_JITTER: Meters = Meters(40_000.0);

/// The distance at which influence has fallen to one half.
const INFLUENCE_CORE: Meters = Meters(160_000.0);

/// The distance at and past which influence is zero.
pub(crate) const INFLUENCE_REACH: Meters = Meters(320_000.0);

/// The power the outer taper is raised to: `2 (R - C) / C`, the one exponent
/// that matches the inner parabola's slope at the core edge.
const INFLUENCE_TAPER: f32 = 2.0 * (INFLUENCE_REACH.0 - INFLUENCE_CORE.0) / INFLUENCE_CORE.0;

/// The centroid radius at which the advancement curve reaches one. Far
/// enough that the first four rings read at most 0.15, so they field small
/// hulls only; medium hulls appear near 2,000 km and the largest past
/// 3,000 km.
const ADVANCEMENT_SATURATION: Meters = Meters(4_000_000.0);

/// The seeded advancement offset as a share of the curve value: a
/// civilization reads `curve * (1 + [-0.1, 0.1))`. Scaled by the curve so an
/// inner civilization varies by a few hundredths and cannot lift its ring
/// into larger hulls, while one at saturation still varies by a tenth.
const ADVANCEMENT_VARIATION: f32 = 0.1;

/// The chance a civilization is still living.
const LIVING_CHANCE: f32 = 0.7;

/// The share of civilizations that are lawful: the markets of their living
/// stations do not deal in contraband. One half, so a contraband carrier
/// finds a station that buys it about as often as one that does not.
pub const LAWFUL_SHARE: f32 = 0.5;

/// The selection-weight ratio of a place straight outward from a centroid to
/// one straight inward at the same distance.
const OUTWARD_PREFERENCE: f32 = 4.0;

/// The lowest drawn role preference: each role draws `floor + [0, 1)`.
const ROLE_PREFERENCE_FLOOR: f32 = 0.5;

/// The chance one role is the civilization's specialty.
const SPECIALIST_CHANCE: f32 = 0.15;

/// How close two centroids must be for their civilizations to be
/// neighbours: the smallest round radius above the farthest two face-adjacent
/// centroids can lie (`sqrt((L + 2J)^2 + 2 (2J)^2)`, 339.4 km) and 60 km under the
/// nearest two centroids two nodes apart can lie (`L * 2 - 4 J`, 400 km), so
/// every face neighbour is a neighbour and no neighbour lies outside the
/// 3x3x3 block of nodes round a node, for every seed.
pub const RELATION_NEIGHBOUR_RADIUS: Meters = Meters(340_000.0);

/// The share of neighbour pairs whose drawn edge is Ally.
pub const RELATION_ALLY_SHARE: f32 = 0.25;

/// The share of neighbour pairs whose drawn edge is Enemy, before the
/// designated rival turns more.
pub const RELATION_ENEMY_SHARE: f32 = 0.25;

// Every face pair is within the radius: one lattice step plus two jitters
// apart along the shared axis and two jitters apart on each other axis,
// `(L + 2J)^2 + 2 (2J)^2 < R^2`. No pair two nodes apart is: two steps less
// two jitters toward each other, `R <= 2L - 2J`.
const _: () = assert!(
    (CIVILIZATION_LATTICE.0 + 2.0 * CIVILIZATION_JITTER.0)
        * (CIVILIZATION_LATTICE.0 + 2.0 * CIVILIZATION_JITTER.0)
        + 8.0 * CIVILIZATION_JITTER.0 * CIVILIZATION_JITTER.0
        < RELATION_NEIGHBOUR_RADIUS.0 * RELATION_NEIGHBOUR_RADIUS.0
        && RELATION_NEIGHBOUR_RADIUS.0
            <= 2.0 * CIVILIZATION_LATTICE.0 - 2.0 * CIVILIZATION_JITTER.0
);

/// How much a specialty multiplies that role's preference. A scavenger
/// specialist is the pirate-like case.
const SPECIALIST_FACTOR: f32 = 4.0;

/// The chance a civilization fields no scavengers, and separately the chance
/// it fields no armored ships. Civilian and industrial preference never reach
/// zero, so a civilization with no eligible weapon still has a buildable role.
const FIGHTER_ABSENT_CHANCE: f32 = 0.15;

// Coverage: the farthest point from its nearest centroid is a lattice-gap
// corner with every jitter pulled away, `sqrt(3) * (L / 2 + J)`, 277 km. It
// must stay inside the reach, or some place has no civilization.
const _: () = assert!(
    3.0 * (CIVILIZATION_LATTICE.0 * 0.5 + CIVILIZATION_JITTER.0)
        * (CIVILIZATION_LATTICE.0 * 0.5 + CIVILIZATION_JITTER.0)
        < INFLUENCE_REACH.0 * INFLUENCE_REACH.0
);

// The taper exponent is above one, so influence meets zero with zero slope:
// `0 < C < 2R / 3`.
const _: () = assert!(INFLUENCE_CORE.0 > 0.0 && 3.0 * INFLUENCE_CORE.0 < 2.0 * INFLUENCE_REACH.0);

/// Whether a civilization still fields intact ships or only left derelicts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CivilizationStatusType {
    /// Its ships are intact.
    Living,
    /// It left derelicts.
    Extinct,
}

/// One seeded civilization.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Civilization {
    /// Its stable identity.
    pub id: CivilizationId,
    /// Where its influence is centred.
    pub centroid: Meters3,
    /// Whether it is living or extinct, drawn independently of advancement
    /// and distance.
    pub status: CivilizationStatusType,
    /// Its advancement in `[0, 1]`: the curve read at the centroid's distance
    /// from the origin, plus a seeded offset scaled by that curve value.
    pub advancement: f32,
    /// Its seeded preference for each role, in [`ShipRoleType::ALL`] order.
    /// Each is at least zero; only fighter roles can be zero.
    pub role_preference: [f32; 4],
    /// Its seeded relation toward the player, drawn independently of every
    /// other trait: Enemy, Ally or Neutral with one chance in three each. The
    /// player's events move the table relation off it; its crews fly the
    /// effective relation's side.
    pub relation: RelationType,
    /// Whether the markets of its living stations refuse to deal in
    /// contraband: one unit draw off its own `lawful` stream against
    /// [`LAWFUL_SHARE`], independent of every other trait. A function of the
    /// id alone, so no save stores it.
    pub lawful: bool,
}

impl Civilization {
    /// The weight of each role at a place with `environment`, in
    /// [`ShipRoleType::ALL`] order.
    ///
    /// Preference times an advancement factor times a local factor. Lower
    /// advancement favors scavengers and higher favors armored ships;
    /// material and volatiles favor industrial hulls and traffic favors
    /// civilian and armored ones. BEFORE content eligibility: a fighter role
    /// with no eligible weapon is not removed here.
    pub fn role_weights(&self, environment: Environment) -> [f32; 4] {
        let Environment {
            material_density: m,
            volatiles: v,
            human_activity: h,
        } = environment;
        let a = self.advancement;
        let factors = ShipRoleType::ALL.map(|role| match role {
            ShipRoleType::Civilian => 0.5 + h,
            ShipRoleType::Industrial => (0.5 + m) * (0.75 + 0.5 * v),
            ShipRoleType::Scavenger => 1.0 - 0.8 * a,
            ShipRoleType::Armored => (0.4 + 0.6 * a) * (0.75 + 0.5 * h),
        });
        std::array::from_fn(|index| self.role_preference[index] * factors[index])
    }
}

/// One civilization in reach of a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CivilizationReach {
    /// The civilization.
    pub civilization: Civilization,
    /// The 3D distance from the place to its centroid, below the reach.
    pub distance: Meters,
    /// Its influence at the place, above zero.
    pub influence: f32,
    /// Its influence times the outward factor: the weight a static ship at
    /// the place is drawn from it with.
    pub selection_weight: f32,
}

/// The civilizations of one world seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CivilizationField {
    world_seed: u32,
}

impl CivilizationField {
    /// The civilizations `world_seed` opens.
    pub fn new(world_seed: u32) -> Self {
        Self { world_seed }
    }

    /// The civilization at `node`. Every draw is a fixed number off its own
    /// stream, so an outcome never shifts a later draw.
    pub fn civilization(&self, node: [i32; 3]) -> Civilization {
        let id = CivilizationId {
            world_seed: self.world_seed,
            node,
        };

        let mut centroid = id.stream(b"centroid");
        let [x, y, z] = node.map(|index| {
            index as f32 * CIVILIZATION_LATTICE.0 + centroid.signed() * CIVILIZATION_JITTER.0
        });
        let centroid = Meters3::new(x, y, z);

        let status = if id.stream(b"status").unit() < LIVING_CHANCE {
            CivilizationStatusType::Living
        } else {
            CivilizationStatusType::Extinct
        };

        let curve = advancement_curve(centroid.length());
        let offset = id.stream(b"advancement").signed() * ADVANCEMENT_VARIATION;
        let advancement = (curve * (1.0 + offset)).clamp(0.0, 1.0);

        let mut roles = id.stream(b"roles");
        let mut role_preference: [f32; 4] =
            std::array::from_fn(|_| ROLE_PREFERENCE_FLOOR + roles.unit());
        let specialist = roles.unit() < SPECIALIST_CHANCE;
        let specialty = ((roles.unit() * 4.0) as usize).min(3);
        if specialist {
            role_preference[specialty] *= SPECIALIST_FACTOR;
        }
        let no_scavengers = roles.unit() < FIGHTER_ABSENT_CHANCE;
        let no_armored = roles.unit() < FIGHTER_ABSENT_CHANCE;
        if no_scavengers {
            role_preference[2] = 0.0;
        }
        if no_armored {
            role_preference[3] = 0.0;
        }

        let relations = [
            RelationType::Enemy,
            RelationType::Ally,
            RelationType::Neutral,
        ];
        let relation = relations[((id.stream(b"allegiance").unit() * 3.0) as usize).min(2)];

        let lawful = id.stream(b"lawful").unit() < LAWFUL_SHARE;

        Civilization {
            id,
            centroid,
            status,
            advancement,
            role_preference,
            relation,
            lawful,
        }
    }

    /// The living neighbours of `node`: every living civilization other than
    /// `node`'s whose centroid is closer than [`RELATION_NEIGHBOUR_RADIUS`], in
    /// node order; none for an extinct node, which holds no edge. Only the
    /// 3x3x3 block round the node is read: the lattice and jitter bound
    /// every farther pair past the radius.
    pub fn neighbours(&self, node: [i32; 3]) -> Vec<Civilization> {
        let centre = self.civilization(node);
        let mut found = Vec::new();
        if centre.status != CivilizationStatusType::Living {
            return found;
        }
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if (dx, dy, dz) == (0, 0, 0) {
                        continue;
                    }
                    let other = self.civilization([node[0] + dx, node[1] + dy, node[2] + dz]);
                    if other.status == CivilizationStatusType::Living
                        && centre.centroid.distance(other.centroid).0 < RELATION_NEIGHBOUR_RADIUS.0
                    {
                        found.push(other);
                    }
                }
            }
        }
        found
    }

    /// The relation two living neighbours `a` and `b` hold toward each other:
    /// the drawn edge, turned Enemy when either designates the other as its
    /// rival. `None` when they are not living neighbours. Symmetric: the
    /// pair stream is keyed by the two nodes in order, and each designation
    /// reads only its own civilization's drawn edges.
    pub fn edge(&self, a: [i32; 3], b: [i32; 3]) -> Option<RelationType> {
        if a == b || !self.neighbours(a).iter().any(|other| other.id.node == b) {
            return None;
        }
        let drawn = self.drawn_edge(a, b);
        if drawn == RelationType::Enemy || self.rival(a) == Some(b) || self.rival(b) == Some(a) {
            return Some(RelationType::Enemy);
        }
        Some(drawn)
    }

    /// The pair stream of `a` and `b`: the world seed, `relation` and the two
    /// nodes in lexicographic order, so either end reads the same draws.
    fn pair_stream(&self, a: [i32; 3], b: [i32; 3]) -> SeedStream {
        let (first, second) = if a <= b { (a, b) } else { (b, a) };
        let mut hash = Fnv32::new()
            .write(&self.world_seed.to_le_bytes())
            .write(b"relation");
        for index in first.into_iter().chain(second) {
            hash = hash.write(&index.to_le_bytes());
        }
        SeedStream::new(hash.finish())
    }

    /// The edge the pair stream draws before any rival: the first draw
    /// against the shares.
    fn drawn_edge(&self, a: [i32; 3], b: [i32; 3]) -> RelationType {
        let unit = self.pair_stream(a, b).unit();
        if unit < RELATION_ALLY_SHARE {
            RelationType::Ally
        } else if unit >= 1.0 - RELATION_ENEMY_SHARE {
            RelationType::Enemy
        } else {
            RelationType::Neutral
        }
    }

    /// The living neighbour `node` designates as its rival: `None` when it
    /// has no living neighbour or one of its drawn edges is Enemy already;
    /// else the neighbour with the lowest second draw of their pair stream.
    fn rival(&self, node: [i32; 3]) -> Option<[i32; 3]> {
        let neighbours = self.neighbours(node);
        if neighbours
            .iter()
            .any(|other| self.drawn_edge(node, other.id.node) == RelationType::Enemy)
        {
            return None;
        }
        neighbours
            .iter()
            .map(|other| {
                let mut stream = self.pair_stream(node, other.id.node);
                let _first = stream.unit();
                (stream.unit(), other.id.node)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, other)| other)
    }

    /// Every civilization whose centroid is closer to `position` than the
    /// reach, in node order.
    ///
    /// A bounded scan: the nodes whose jittered centroid could be in reach,
    /// at most four per axis.
    ///
    /// # Errors
    ///
    /// [`SectorFault::InvalidGeometry`] for a position that is not finite or
    /// whose nodes fall outside `i32`, and [`SectorFault::Generation`] for a
    /// position with no civilization in reach. The lattice constants make the
    /// second unreachable; if it happens, it is a bug in them, and a place
    /// with no civilization must not quietly draw nothing.
    pub fn in_reach(&self, position: Meters3) -> Result<Vec<CivilizationReach>, SectorFault> {
        let refuse = || SectorFault::InvalidGeometry {
            id: "civilization_reach".to_string(),
        };
        if !position.get().is_finite() {
            return Err(refuse());
        }
        let lattice = f64::from(CIVILIZATION_LATTICE.0);
        let margin = f64::from(INFLUENCE_REACH.0 + CIVILIZATION_JITTER.0);
        let mut ranges = [(0, 0); 3];
        for (range, axis) in ranges.iter_mut().zip(position.get().to_array()) {
            let low = ((f64::from(axis) - margin) / lattice).ceil();
            let high = ((f64::from(axis) + margin) / lattice).floor();
            if low < f64::from(i32::MIN) || high > f64::from(i32::MAX) {
                return Err(refuse());
            }
            *range = (low as i32, high as i32);
        }

        let mut reach = Vec::new();
        for x in ranges[0].0..=ranges[0].1 {
            for y in ranges[1].0..=ranges[1].1 {
                for z in ranges[2].0..=ranges[2].1 {
                    let civilization = self.civilization([x, y, z]);
                    let distance = position.distance(civilization.centroid);
                    if distance.0 >= INFLUENCE_REACH.0 {
                        continue;
                    }
                    let influence = influence(distance);
                    reach.push(CivilizationReach {
                        civilization,
                        distance,
                        influence,
                        selection_weight: influence
                            * outward_factor(position, civilization.centroid),
                    });
                }
            }
        }

        if reach.is_empty() {
            let at = position.get();
            return Err(SectorFault::Generation {
                id: "civilization_reach".to_string(),
                field: "coverage",
                value: format!(
                    "no civilization within {} m of {:.0} {:.0} {:.0} m",
                    INFLUENCE_REACH.0, at.x, at.y, at.z
                ),
            });
        }
        Ok(reach)
    }
}

/// The advancement a centroid at `radius` from the world origin reads before
/// its seeded offset: a smoothstep from zero at the origin to one at
/// [`ADVANCEMENT_SATURATION`]. Slow early and fast late, so many small ships
/// come first and larger ones only far out; a straight ramp to the same
/// radius would read the first ring at 0.06, not 0.01.
fn advancement_curve(radius: Meters) -> f32 {
    ramp(radius.0, 0.0, ADVANCEMENT_SATURATION.0)
}

/// A civilization's influence at `distance` from its centroid.
///
/// Two parabolas joined with matching value and slope at the core edge:
/// `1 - (d/C)^2 / 2` inside the core, then `((R - d)/(R - C))^k / 2` out to
/// the reach. One at the centroid, one half at the core edge, positive inside
/// the reach, and zero with zero slope at and past it.
fn influence(distance: Meters) -> f32 {
    let (core, reach) = (INFLUENCE_CORE.0, INFLUENCE_REACH.0);
    let d = distance.0;
    if d >= reach {
        0.0
    } else if d <= core {
        1.0 - 0.5 * (d / core) * (d / core)
    } else {
        0.5 * ((reach - d) / (reach - core)).powf(INFLUENCE_TAPER)
    }
}

/// How much a place farther from the world origin than a centroid is favored
/// over one nearer to it.
///
/// Linear in the radial fraction `x = (|p| - |c|) / |p - c|`, which is `1`
/// straight outward, `-1` straight inward and `0` sideways: the factor is
/// [`OUTWARD_PREFERENCE`] outward, one inward and their mean sideways, so the
/// ratio holds at any distance and inward selection stays possible.
fn outward_factor(position: Meters3, centroid: Meters3) -> f32 {
    let distance = position.distance(centroid).0;
    let x = if distance > 0.0 {
        // The triangle inequality bounds this to [-1, 1]; the clamp only
        // absorbs rounding.
        ((position.length().0 - centroid.length().0) / distance).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    1.0 + (OUTWARD_PREFERENCE - 1.0) * (1.0 + x) * 0.5
}

#[cfg(test)]
pub(crate) mod sweep {
    //! The seeds and nodes the relation sweep tests of this crate run over.

    /// The seeds the relation sweep runs: the three above and the thirteen the
    /// research census used.
    pub(crate) const SWEEP_SEEDS: [u32; 16] = [
        20_260_922,
        12_345,
        4_000_000_000,
        1,
        2,
        3,
        7,
        10,
        42,
        99,
        1234,
        2026,
        31337,
        65536,
        123_456_789,
        987_654_321,
    ];

    /// Every node of the sweep's centre cube.
    pub(crate) fn sweep_nodes() -> impl Iterator<Item = [i32; 3]> {
        (-4..=4).flat_map(|x| (-4..=4).flat_map(move |y| (-4..=4).map(move |z| [x, y, z])))
    }
}
