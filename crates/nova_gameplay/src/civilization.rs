//! Who a generated body belongs to, and where its civilization stands with
//! the player.
//!
//! A [`CivilizationId`] is the stable identity of one seeded civilization of
//! the open world: the generator draws every trait of the civilization off
//! streams keyed by it, a generated trader carries it in its
//! [`crate::market::TraderMarket`], and a frozen record keeps it with the
//! hull. A civilization holds one [`RelationType`] toward the player, and one
//! toward each living neighbour; never a float. The seed draws both; the
//! player's events move the first: [`CivilizationRelations`] is the player's
//! saved table of the civilizations whose relation differs from the seed or
//! that have something pending (offences inside the window, merits toward a
//! step, a provocation, a decay clock). The world layer stamps it with the
//! play-time clock, prunes it as the clock passes each window, clears it
//! with the frozen ledger, saves it with the player and writes the effective
//! relation's side onto every live body of the civilization, so admission, the
//! AI and the HUD keep reading `Allegiance` alone.
//!
//! The seed's edge between two neighbours never moves. The world layer
//! writes it on the same bodies as a [`CivilizationHostility`]: the body's
//! civilization and the neighbours it is Enemy with, so two ships of hostile
//! civilizations read as hostile to each other
//! ([`crate::hostility::ship_hostility`]) whatever their sides.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use bevy::prelude::*;

use crate::{
    hash::prelude::{Fnv32, SeedStream},
    hostility::Allegiance,
    market::ShipRoleType,
};

/// Glob-import surface: `use nova_gameplay::civilization::prelude::*`.
pub mod prelude {
    pub use super::{
        seeded_name, CivilizationHostility, CivilizationId, CivilizationRelations, ContactName,
        HullIdentity, HullIdentityType, RelationChanged, RelationRecord, RelationStep,
        RelationType, SetRelationRequest, StationPosterCivilization, ENEMY_DECAY_SECONDS,
        MERIT_STEP, OFFENCE_STEP, OFFENCE_WINDOW_SECONDS, PROVOKED_WINDOW_SECONDS,
    };
}

/// The chance a name has three syllables rather than two.
const NAME_THREE_SYLLABLE_CHANCE: f32 = 0.5;

/// The syllables a name is composed from. Content: a change renames every
/// civilization and every generated planet in every world.
const NAME_SYLLABLES: [&str; 24] = [
    "an", "bel", "cor", "da", "el", "fen", "gar", "hal", "is", "jor", "ka", "lun", "mar", "nor",
    "os", "pra", "quel", "ren", "sol", "tev", "ur", "vas", "wen", "zo",
];

/// A civilization's stable machine identity: the world seed and its signed
/// lattice node.
///
/// Never a hash and never a name. Two nodes whose draw streams collide still
/// have distinct identities, and two civilizations may share a display name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct CivilizationId {
    /// The world seed the civilization was drawn from.
    pub world_seed: u32,
    /// Its node on the civilization lattice.
    pub node: [i32; 3],
}

impl CivilizationId {
    /// The display name: two or three syllables, first letter capitalized.
    ///
    /// A pure function of the identity. Names repeat across a world, so a
    /// name must not be used to find a civilization.
    pub fn name(self) -> String {
        seeded_name(&mut self.stream(b"name"))
    }

    /// The draw stream for one aspect of this civilization: the FNV-1a 32
    /// of the world seed, `civilization`, `aspect` and the node, each index
    /// little-endian.
    ///
    /// Public so the generator that draws a civilization's centroid, status,
    /// advancement and roles keys them the same way [`name`](Self::name)
    /// is keyed. Each aspect has its own stream, so retuning one aspect
    /// cannot move another: a new name inventory keeps every centroid and
    /// status. A change to this keying moves every civilization in every
    /// world.
    pub fn stream(self, aspect: &[u8]) -> SeedStream {
        SeedStream::new(
            Fnv32::new()
                .write(&self.world_seed.to_le_bytes())
                .write(b"civilization")
                .write(aspect)
                .write(&self.node[0].to_le_bytes())
                .write(&self.node[1].to_le_bytes())
                .write(&self.node[2].to_le_bytes())
                .finish(),
        )
    }
}

/// A proper name drawn from `stream`: two or three syllables, first letter
/// capitalized. A civilization and a generated planet are named by it, each
/// off its own stream.
///
/// Four draws every time - the count and three syllables - so the syllable
/// count does not shift any later draw.
pub fn seeded_name(stream: &mut SeedStream) -> String {
    let syllables = if stream.unit() < 1.0 - NAME_THREE_SYLLABLE_CHANCE {
        2
    } else {
        3
    };
    let drawn: [&str; 3] = std::array::from_fn(|_| {
        let index = (stream.unit() * NAME_SYLLABLES.len() as f32) as usize;
        NAME_SYLLABLES[index.min(NAME_SYLLABLES.len() - 1)]
    });
    let joined = drawn[..syllables].concat();
    let mut letters = joined.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

impl fmt::Display for CivilizationId {
    /// `civ_<x>_<y>_<z>@<seed>`, a negative index written `n<abs>`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "civ")?;
        for index in self.node {
            if index < 0 {
                write!(formatter, "_n{}", index.unsigned_abs())?;
            } else {
                write!(formatter, "_{index}")?;
            }
        }
        write!(formatter, "@{}", self.world_seed)
    }
}

/// The civilization a live generated body fights for, and the neighbours
/// whose seeded edge with it is Enemy.
///
/// The world layer writes it on the bodies whose side it writes from their
/// civilization's relation, and removes it from a body that leaves its
/// civilization: a station the player owns, an escort in the player's fleet,
/// a neutralized hull. Never saved: it is derived from the civilization id
/// every frame. Never on the player's ship, so a pair with the player
/// relates by its sides and retaliation alone; a body without it (an
/// authored scenario's ship) relates the same way.
#[derive(Component, Clone, Debug, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct CivilizationHostility {
    /// The body's civilization.
    pub civilization: CivilizationId,
    /// The living neighbours its civilization is Enemy with, in node order.
    pub enemies: Vec<CivilizationId>,
}

impl CivilizationHostility {
    /// Whether the two bodies' civilizations are Enemy with each other:
    /// either names the other's civilization. Two bodies of one civilization
    /// never are.
    pub fn hostile_to(&self, other: &Self) -> bool {
        self.enemies.contains(&other.civilization) || other.enemies.contains(&self.civilization)
    }
}

/// What a generated hull is: the civilization that built it and what it
/// was built as. Every readout names the hull by it ([`ContactName`]).
///
/// The generator puts it on a ship or station root beside the generated
/// `Name`. A Rename and a station buy take it off, so a hull the player
/// named reads that name. A sector record does not keep it: a thaw puts it
/// back from the cell's regenerated entry while the body still carries the
/// name the generator gave it, and a station job's body takes it from its
/// standing posting and its poster. A hire keeps it on the escort it spawns
/// again, and the fleet record keeps it across a Load. A wreck keeps it:
/// its state reads apart from its identity.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct HullIdentity {
    /// The civilization that built the hull.
    pub civilization: CivilizationId,
    /// What it was built as.
    pub kind: HullIdentityType,
}

/// A station's board still uses its original civilization after public trade closes.
#[derive(Component, Clone, Copy, Debug)]
pub struct StationPosterCivilization(pub CivilizationId);

/// What a generated hull was built as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum HullIdentityType {
    /// A ship of a role. A wreck keeps the role it was built for.
    Ship(ShipRoleType),
    /// A station.
    Station,
}

impl HullIdentityType {
    /// The word a readout names the hull by: `Scavenger`, `Station`.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Ship(ShipRoleType::Civilian) => "Civilian",
            Self::Ship(ShipRoleType::Industrial) => "Industrial",
            Self::Ship(ShipRoleType::Scavenger) => "Scavenger",
            Self::Ship(ShipRoleType::Armored) => "Armored",
            Self::Station => "Station",
        }
    }
}

/// A body's name as a readout shows it: `Faction / Body` for a hull with a
/// [`HullIdentity`], else the body's own name. No status and no relation:
/// a readout shows those apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactName {
    /// The civilization that built the hull; `None` for a body with no
    /// generated identity.
    pub faction: Option<String>,
    /// What the hull is, or the body's own name.
    pub body: String,
}

impl ContactName {
    /// The name of a body with `name` and `identity`: the identity when it
    /// has one, else its name. `None` for a body with neither.
    pub fn of(name: Option<&Name>, identity: Option<&HullIdentity>) -> Option<Self> {
        match identity {
            Some(identity) => Some(Self::generated(identity.civilization, identity.kind)),
            None => name.map(|name| Self {
                faction: None,
                body: name.as_str().to_string(),
            }),
        }
    }

    /// The name of a hull `civilization` built as `kind`.
    pub fn generated(civilization: CivilizationId, kind: HullIdentityType) -> Self {
        Self {
            faction: Some(civilization.name()),
            body: kind.title().to_string(),
        }
    }
}

impl fmt::Display for ContactName {
    /// `Halurmar / Scavenger`, or the body's own name.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.faction {
            Some(faction) => write!(formatter, "{faction} / {}", self.body),
            None => formatter.write_str(&self.body),
        }
    }
}

/// How many offences inside [`OFFENCE_WINDOW_SECONDS`] step a civilization
/// down one relation. The first two move nothing: a grace count.
pub const OFFENCE_STEP: u32 = 3;

/// The play seconds an offence counts toward a step: one hour. Longer than
/// a session's worth of raids on one civilization, so a paced pirate still
/// flips it; forgotten after, so three kills a week apart never add up.
pub const OFFENCE_WINDOW_SECONDS: f64 = 3_600.0;

/// How many jobs handed in at a civilization's stations step it up one.
pub const MERIT_STEP: u32 = 3;

/// The play seconds a provoked civilization reads Enemy: fifteen minutes.
/// Longer than a round trip to the next cluster, so waiting at the door
/// does not pay;
/// shorter than a session, so the sanction ends while the player still
/// knows what earned it.
pub const PROVOKED_WINDOW_SECONDS: f64 = 900.0;

/// The play seconds with no new offence after which a civilization the
/// player's events made Enemy returns to Neutral: two hours.
pub const ENEMY_DECAY_SECONDS: f64 = 7_200.0;

/// The relation a civilization holds toward the player, or two neighbouring
/// civilizations hold toward each other. Closed: never a float, never shown
/// as a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RelationType {
    /// Its crews fly the player's side; its stations sell escorts and
    /// themselves.
    Ally,
    /// Bystanders: its crews answer fire, its stations admit and trade.
    Neutral,
    /// Its crews engage on sight and its stations refuse the dock.
    Enemy,
}

impl RelationType {
    /// The relation's name, which is its variant's: what a scenario event's
    /// `from` and `to` fields carry.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ally => "Ally",
            Self::Neutral => "Neutral",
            Self::Enemy => "Enemy",
        }
    }

    /// The side a body of a civilization on this relation flies.
    pub fn side(self) -> Allegiance {
        match self {
            Self::Ally => Allegiance::Player,
            Self::Neutral => Allegiance::Neutral,
            Self::Enemy => Allegiance::Enemy,
        }
    }

    /// The relation a side reads as: the seed draws a side, the table holds a
    /// relation.
    pub fn from_side(side: Allegiance) -> Self {
        match side {
            Allegiance::Player => Self::Ally,
            Allegiance::Neutral => Self::Neutral,
            Allegiance::Enemy => Self::Enemy,
        }
    }

    /// One step down (`-1`: Ally -> Neutral -> Enemy) or up (`+1`), saturating
    /// at both ends. Zero or a larger magnitude is a caller fault.
    pub fn stepped(self, by: i8) -> Self {
        let rank = match self {
            Self::Enemy => 0_i8,
            Self::Neutral => 1,
            Self::Ally => 2,
        };
        match (rank + by).clamp(0, 2) {
            0 => Self::Enemy,
            1 => Self::Neutral,
            _ => Self::Ally,
        }
    }
}

/// One civilization's saved relation with the player. A civilization with
/// no record stands as the seed drew it with nothing pending.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RelationRecord {
    /// The table relation: the seed's, moved by the player's events.
    pub relation: RelationType,
    /// The play-time stamps of the offences inside the window, oldest first.
    pub offences: Vec<f64>,
    /// Jobs handed in toward the next step up.
    pub merits: u32,
    /// The play-time stamp of the latest provocation, while it holds.
    pub provoked_at: Option<f64>,
    /// The play time an event (an offence step or a propagated step) made
    /// the civilization Enemy, restarted by every later offence; `None` for
    /// a civilization that is not Enemy or is Enemy by the seed alone. Drives
    /// the decay.
    pub enemy_since: Option<f64>,
}

impl RelationRecord {
    fn seeded(relation: RelationType) -> Self {
        Self {
            relation,
            offences: Vec::new(),
            merits: 0,
            provoked_at: None,
            enemy_since: None,
        }
    }

    /// Whether the record says anything the seed does not.
    fn is_seeded(&self, seeded: RelationType) -> bool {
        self.relation == seeded
            && self.offences.is_empty()
            && self.merits == 0
            && self.provoked_at.is_none()
            && self.enemy_since.is_none()
    }
}

/// One change of a civilization's table relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelationStep {
    /// The civilization whose relation moved.
    pub civilization: CivilizationId,
    /// Its relation before.
    pub from: RelationType,
    /// Its relation after.
    pub to: RelationType,
}

/// Raised by whatever moved a civilization's table relation, once per
/// [`RelationStep`]: the open world for an offence, the neighbours it reaches
/// and the decay; the Jobs pane for a merit; the Factions pane for a bought
/// ceasefire; the open world again for a [`SetRelationRequest`] it applied. A
/// provocation moves no table relation and raises none, and neither does a
/// Load, which restores the table in place.
#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelationChanged(pub RelationStep);

/// Asks the open world to put `civilization` on `relation` toward the player
/// ([`CivilizationRelations::set`]). Raised by the scenario action `SetRelation`,
/// which has resolved the civilization from a body that carries a
/// [`crate::market::TraderMarket`]. The open world owns the seed's draw, so
/// it applies the request and raises [`RelationChanged`] when the relation
/// moved.
#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetRelationRequest {
    /// The civilization to move.
    pub civilization: CivilizationId,
    /// The table relation it takes.
    pub relation: RelationType,
}

/// The player's table of civilization relations: sparse, one record per
/// civilization whose relation differs from the seed or has something
/// pending, and every civilization the player has met. The world layer
/// moves it; admission never reads it, since the world layer writes each
/// effective relation's side onto the bodies.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct CivilizationRelations {
    records: BTreeMap<CivilizationId, RelationRecord>,
    /// Every civilization met: one that ever held a record, and the keeper
    /// of every living station the player found ([`Self::meet`]). A record
    /// that clears leaves its civilization met.
    met: BTreeSet<CivilizationId>,
}

impl CivilizationRelations {
    /// The table relation of `civilization`, whose seed drew `seeded`.
    pub fn relation(&self, civilization: &CivilizationId, seeded: RelationType) -> RelationType {
        self.records
            .get(civilization)
            .map_or(seeded, |record| record.relation)
    }

    /// The relation the civilization's bodies act on at `now`: Enemy while a
    /// provocation holds, the table relation otherwise.
    pub fn effective(
        &self,
        civilization: &CivilizationId,
        seeded: RelationType,
        now: f64,
    ) -> RelationType {
        match self.records.get(civilization) {
            Some(record) => {
                let provoked = record
                    .provoked_at
                    .is_some_and(|at| now - at < PROVOKED_WINDOW_SECONDS);
                if provoked {
                    RelationType::Enemy
                } else {
                    record.relation
                }
            }
            None => seeded,
        }
    }

    /// The record of `civilization`, if it has one.
    pub fn record(&self, civilization: &CivilizationId) -> Option<&RelationRecord> {
        self.records.get(civilization)
    }

    /// Every civilization the player has met, in id order.
    pub fn met(&self) -> &BTreeSet<CivilizationId> {
        &self.met
    }

    /// Meet `civilization`: the player found a living station it keeps.
    /// Whether it was not met before.
    pub fn meet(&mut self, civilization: CivilizationId) -> bool {
        self.met.insert(civilization)
    }

    fn entry(&mut self, civilization: CivilizationId, seeded: RelationType) -> &mut RelationRecord {
        self.met.insert(civilization);
        self.records
            .entry(civilization)
            .or_insert_with(|| RelationRecord::seeded(seeded))
    }

    fn prune(&mut self, civilization: &CivilizationId, seeded: RelationType) {
        if self
            .records
            .get(civilization)
            .is_some_and(|record| record.is_seeded(seeded))
        {
            self.records.remove(civilization);
        }
    }

    /// Move `civilization` by `by` (`-1` down, `+1` up) at `now`, saturating.
    /// A step to Enemy stamps `enemy_since`; a step out of Enemy clears it.
    /// A saturated step is `None`.
    fn step(
        &mut self,
        civilization: CivilizationId,
        seeded: RelationType,
        by: i8,
        now: f64,
    ) -> Option<RelationStep> {
        let record = self.entry(civilization, seeded);
        let from = record.relation;
        let to = from.stepped(by);
        if to == from {
            self.prune(&civilization, seeded);
            return None;
        }
        record.relation = to;
        if to == RelationType::Enemy {
            record.enemy_since = Some(now);
        } else if from == RelationType::Enemy {
            record.enemy_since = None;
        }
        Some(RelationStep {
            civilization,
            from,
            to,
        })
    }

    /// Put `civilization` on the table relation `to` at `now`, whatever moved
    /// it before: a scenario's write, not a step the player earned.
    ///
    /// A civilization already on `to` keeps its record as it is and gives
    /// `None`: nothing pending is cleared, and a provocation that holds
    /// still reads Enemy.
    ///
    /// Any other write replaces the record. The offences, the merits and the
    /// provocation clear for every target: the civilization starts clean on
    /// its new relation, so a pending tally cannot step it away one event
    /// later. `enemy_since` is `now`
    /// when `to` is Enemy and the seed drew another relation, and `None`
    /// otherwise. So a scripted Enemy is an Enemy by events: it decays to
    /// Neutral after [`ENEMY_DECAY_SECONDS`] with no new offence and a bought
    /// ceasefire ends it. A script that
    /// wants it held sets it again on the `RelationChanged` the decay raises.
    /// A write of the seed's own relation leaves nothing the seed does not
    /// say, so the record is dropped: a seeded Enemy never decays.
    pub fn set(
        &mut self,
        civilization: CivilizationId,
        seeded: RelationType,
        to: RelationType,
        now: f64,
    ) -> Option<RelationStep> {
        let from = self.relation(&civilization, seeded);
        if from == to {
            return None;
        }
        let mut record = RelationRecord::seeded(to);
        if to == RelationType::Enemy && seeded != RelationType::Enemy {
            record.enemy_since = Some(now);
        }
        self.met.insert(civilization);
        self.records.insert(civilization, record);
        self.prune(&civilization, seeded);
        Some(RelationStep {
            civilization,
            from,
            to,
        })
    }

    /// Record an offence against `civilization` at `now`: the player
    /// neutralized an intact hull of it. The window's offences are kept; at
    /// [`OFFENCE_STEP`] the civilization steps down one and the tally
    /// clears. An offence while Enemy by events restarts its decay. The step
    /// it caused, for propagation.
    pub fn offence(
        &mut self,
        civilization: CivilizationId,
        seeded: RelationType,
        now: f64,
    ) -> Option<RelationStep> {
        let record = self.entry(civilization, seeded);
        record
            .offences
            .retain(|at| now - at < OFFENCE_WINDOW_SECONDS);
        record.offences.push(now);
        if record.enemy_since.is_some() {
            record.enemy_since = Some(now);
        }
        if record.offences.len() < OFFENCE_STEP as usize {
            return None;
        }
        record.offences.clear();
        self.step(civilization, seeded, -1, now)
    }

    /// Record a merit for `civilization`: the player handed in a job one of
    /// its stations posted. At [`MERIT_STEP`] the civilization steps up one
    /// and the count clears. Merits never propagate.
    pub fn merit(
        &mut self,
        civilization: CivilizationId,
        seeded: RelationType,
        now: f64,
    ) -> Option<RelationStep> {
        let record = self.entry(civilization, seeded);
        record.merits += 1;
        if record.merits < MERIT_STEP {
            return None;
        }
        record.merits = 0;
        self.step(civilization, seeded, 1, now)
    }

    /// Move a neighbour by `by` because a neighbour of its stepped: an Ally
    /// edge follows, an Enemy edge warms. Never propagates further.
    pub fn propagate(
        &mut self,
        civilization: CivilizationId,
        seeded: RelationType,
        by: i8,
        now: f64,
    ) -> Option<RelationStep> {
        self.step(civilization, seeded, by, now)
    }

    /// Stamp a provocation at `now`: the player's damage to a body of the
    /// civilization crossed the threshold. Its bodies read Enemy for
    /// [`PROVOKED_WINDOW_SECONDS`]; a later provocation restarts the window.
    pub fn provoke(&mut self, civilization: CivilizationId, seeded: RelationType, now: f64) {
        self.entry(civilization, seeded).provoked_at = Some(now);
    }

    /// A ceasefire with `civilization`: its price paid, an Enemy returns to
    /// Neutral and every offence and provocation clears. The step, or `None`
    /// when it was not Enemy.
    pub fn ceasefire(
        &mut self,
        civilization: CivilizationId,
        seeded: RelationType,
        now: f64,
    ) -> Option<RelationStep> {
        let record = self.entry(civilization, seeded);
        record.offences.clear();
        record.provoked_at = None;
        let step = if record.relation == RelationType::Enemy {
            self.step(civilization, seeded, 1, now)
        } else {
            None
        };
        self.prune(&civilization, seeded);
        step
    }

    /// Let the clock pass at `now`: offences older than the window are
    /// forgotten, an expired provocation clears, and a civilization Enemy by
    /// events with no offence for [`ENEMY_DECAY_SECONDS`] returns to
    /// Neutral. `seeded` gives each civilization's seed relation. The steps
    /// the decay made; they never propagate.
    pub fn expire(
        &mut self,
        now: f64,
        seeded: impl Fn(&CivilizationId) -> RelationType,
    ) -> Vec<RelationStep> {
        let ids: Vec<CivilizationId> = self.records.keys().copied().collect();
        let mut steps = Vec::new();
        for id in ids {
            let seed = seeded(&id);
            let decayed = {
                let record = self.entry(id, seed);
                record
                    .offences
                    .retain(|at| now - at < OFFENCE_WINDOW_SECONDS);
                if record
                    .provoked_at
                    .is_some_and(|at| now - at >= PROVOKED_WINDOW_SECONDS)
                {
                    record.provoked_at = None;
                }
                record.relation == RelationType::Enemy
                    && record
                        .enemy_since
                        .is_some_and(|since| now - since >= ENEMY_DECAY_SECONDS)
            };
            if decayed {
                if let Some(step) = self.step(id, seed, 1, now) {
                    steps.push(step);
                }
            }
            self.prune(&id, seed);
        }
        steps
    }

    /// Every record, in id order.
    pub fn entries(&self) -> impl Iterator<Item = (&CivilizationId, &RelationRecord)> + '_ {
        self.records.iter()
    }

    /// Whether nothing is recorded and no one is met.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty() && self.met.is_empty()
    }

    /// Forget everything.
    pub fn clear(&mut self) {
        self.records.clear();
        self.met.clear();
    }

    /// Whether a saved table is one a session could have written: every
    /// stamp finite, at least zero and at most `clock_seconds`, the saved
    /// clock; offences oldest first and fewer than [`OFFENCE_STEP`]; merits
    /// below [`MERIT_STEP`]; `enemy_since` only on an Enemy; every recorded
    /// civilization met.
    ///
    /// # Errors
    ///
    /// The first record that is not, named.
    pub fn validate(&self, clock_seconds: f64) -> Result<(), String> {
        let in_clock = |at: f64| at.is_finite() && at >= 0.0 && at <= clock_seconds;
        for (id, record) in &self.records {
            if !self.met.contains(id) {
                return Err(format!("civilization {id} holds a record but is not met"));
            }
            let stamps = record
                .offences
                .iter()
                .chain(record.provoked_at.iter())
                .chain(record.enemy_since.iter());
            for at in stamps {
                if !in_clock(*at) {
                    return Err(format!(
                        "civilization {id} carries a relation stamp at {at} s of play, outside 0..={clock_seconds}"
                    ));
                }
            }
            if record.offences.windows(2).any(|pair| pair[0] > pair[1]) {
                return Err(format!("civilization {id} lists its offences out of order"));
            }
            if record.offences.len() >= OFFENCE_STEP as usize {
                return Err(format!(
                    "civilization {id} holds {} offences, at or past the step of {OFFENCE_STEP}",
                    record.offences.len()
                ));
            }
            if record.merits >= MERIT_STEP {
                return Err(format!(
                    "civilization {id} holds {} merits, at or past the step of {MERIT_STEP}",
                    record.merits
                ));
            }
            if record.enemy_since.is_some() && record.relation != RelationType::Enemy {
                return Err(format!(
                    "civilization {id} is {:?} but stamped Enemy by events",
                    record.relation
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn civilization(node: [i32; 3]) -> CivilizationId {
        CivilizationId {
            world_seed: 7,
            node,
        }
    }

    /// A civilization met by a provocation stays met after the window
    /// closes and its record is dropped; a cleared table meets no one, and
    /// a saved record of a civilization not met is refused.
    #[test]
    fn met_stays_met_after_a_record_clears() {
        let mut table = CivilizationRelations::default();
        let x = civilization([0, 0, 0]);
        let y = civilization([1, 0, 0]);
        table.provoke(x, RelationType::Neutral, 0.0);
        assert!(table.meet(y), "y is met for the first time");
        assert!(!table.meet(y), "y was already met");
        table.expire(PROVOKED_WINDOW_SECONDS, |_| RelationType::Neutral);
        assert!(
            table.record(&x).is_none(),
            "the provocation's record is dropped"
        );
        assert_eq!(table.met().iter().copied().collect::<Vec<_>>(), [x, y]);
        assert!(!table.is_empty(), "a met civilization is recorded");
        assert_eq!(table.validate(PROVOKED_WINDOW_SECONDS), Ok(()));

        let mut unmet = table.clone();
        unmet.provoke(y, RelationType::Neutral, 1.0);
        unmet.met.remove(&y);
        assert!(unmet.validate(PROVOKED_WINDOW_SECONDS).is_err());

        table.clear();
        assert!(table.is_empty() && table.met().is_empty());
    }

    /// Three offences inside the window step a Neutral civilization to
    /// Enemy, the first two move nothing, and an offence outside the window
    /// does not count toward the three.
    #[test]
    fn three_offences_inside_the_window_step_a_civilization_down_once() {
        let mut table = CivilizationRelations::default();
        let x = civilization([0, 0, 0]);
        assert_eq!(table.offence(x, RelationType::Neutral, 10.0), None);
        assert_eq!(table.offence(x, RelationType::Neutral, 20.0), None);
        assert_eq!(
            table.relation(&x, RelationType::Neutral),
            RelationType::Neutral
        );
        let step = table.offence(x, RelationType::Neutral, 30.0);
        assert_eq!(
            step,
            Some(RelationStep {
                civilization: x,
                from: RelationType::Neutral,
                to: RelationType::Enemy,
            })
        );
        assert_eq!(table.record(&x).unwrap().enemy_since, Some(30.0));
        assert!(table.record(&x).unwrap().offences.is_empty());

        // From Ally, two stamps fall out of the window before the third.
        let y = civilization([1, 0, 0]);
        table.offence(y, RelationType::Ally, 0.0);
        table.offence(y, RelationType::Ally, 1.0);
        assert_eq!(
            table.offence(y, RelationType::Ally, OFFENCE_WINDOW_SECONDS + 1.0),
            None
        );
        assert_eq!(table.record(&y).unwrap().offences.len(), 1);

        // Already Enemy: a third offence is a saturated step and restarts
        // the decay clock.
        table.offence(x, RelationType::Neutral, 40.0);
        table.offence(x, RelationType::Neutral, 41.0);
        assert_eq!(table.offence(x, RelationType::Neutral, 42.0), None);
        assert_eq!(table.record(&x).unwrap().enemy_since, Some(42.0));
    }

    /// Three merits step up once; an Enemy after a ceasefire is Neutral with nothing
    /// pending; a civilization back on its seed with nothing pending has no
    /// record.
    #[test]
    fn merits_step_up_and_a_ceasefire_returns_an_enemy_to_neutral() {
        let mut table = CivilizationRelations::default();
        let x = civilization([0, 0, 0]);
        assert_eq!(table.merit(x, RelationType::Neutral, 1.0), None);
        assert_eq!(table.merit(x, RelationType::Neutral, 2.0), None);
        assert_eq!(
            table
                .merit(x, RelationType::Neutral, 3.0)
                .map(|step| step.to),
            Some(RelationType::Ally)
        );
        assert_eq!(table.merit(x, RelationType::Neutral, 4.0), None);
        assert_eq!(table.merit(x, RelationType::Neutral, 5.0), None);
        assert_eq!(
            table.merit(x, RelationType::Neutral, 6.0),
            None,
            "a saturated step is no step"
        );

        let e = civilization([2, 0, 0]);
        table.provoke(e, RelationType::Enemy, 10.0);
        assert_eq!(
            table
                .ceasefire(e, RelationType::Enemy, 11.0)
                .map(|step| step.to),
            Some(RelationType::Neutral)
        );
        let record = table.record(&e).unwrap();
        assert_eq!(record.relation, RelationType::Neutral);
        assert_eq!(record.provoked_at, None);
        assert!(record.offences.is_empty());

        let n = civilization([3, 0, 0]);
        table.provoke(n, RelationType::Neutral, 10.0);
        assert_eq!(table.ceasefire(n, RelationType::Neutral, 11.0), None);
        assert_eq!(table.record(&n), None, "back on the seed, nothing pending");
    }

    /// A provoked civilization reads Enemy until its window passes, whatever
    /// its table relation; the expiry clears the stamp; an Enemy by events
    /// decays to Neutral and a seeded Enemy does not.
    #[test]
    fn a_provocation_reads_enemy_for_its_window_and_an_enemy_by_events_decays() {
        let mut table = CivilizationRelations::default();
        let a = civilization([0, 0, 0]);
        table.provoke(a, RelationType::Ally, 100.0);
        assert_eq!(table.relation(&a, RelationType::Ally), RelationType::Ally);
        assert_eq!(
            table.effective(
                &a,
                RelationType::Ally,
                100.0 + PROVOKED_WINDOW_SECONDS - 1.0
            ),
            RelationType::Enemy
        );
        assert_eq!(
            table.effective(&a, RelationType::Ally, 100.0 + PROVOKED_WINDOW_SECONDS),
            RelationType::Ally
        );
        assert!(table
            .expire(100.0 + PROVOKED_WINDOW_SECONDS, |_| RelationType::Ally)
            .is_empty());
        assert_eq!(table.record(&a), None);

        let x = civilization([1, 0, 0]);
        for at in [0.0, 1.0, 2.0] {
            table.offence(x, RelationType::Neutral, at);
        }
        let steps = table.expire(2.0 + ENEMY_DECAY_SECONDS - 1.0, |_| RelationType::Neutral);
        assert!(steps.is_empty());
        let steps = table.expire(2.0 + ENEMY_DECAY_SECONDS, |_| RelationType::Neutral);
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].to, RelationType::Neutral);
        assert_eq!(table.record(&x), None, "decayed to its seed");

        let seeded_enemy = civilization([2, 0, 0]);
        table.provoke(seeded_enemy, RelationType::Enemy, 0.0);
        assert!(table
            .expire(ENEMY_DECAY_SECONDS * 2.0, |_| RelationType::Enemy)
            .is_empty());
    }

    /// A stamp ahead of the clock, below zero, offences out of order or at
    /// the step, merits at the step, or an Enemy-by-events stamp on a
    /// non-Enemy is a save no session wrote.
    #[test]
    fn a_saved_table_is_refused_when_no_session_could_have_written_it() {
        let mut table = CivilizationRelations::default();
        let x = civilization([0, 0, 0]);
        table.offence(x, RelationType::Neutral, 10.0);
        table.provoke(x, RelationType::Neutral, 20.0);
        assert_eq!(table.validate(20.0), Ok(()));
        assert!(table.validate(19.0).is_err(), "a stamp ahead of the clock");

        let mut bad = table.clone();
        bad.records.get_mut(&x).unwrap().offences = vec![5.0, 4.0];
        assert!(bad.validate(20.0).is_err(), "offences out of order");
        let mut bad = table.clone();
        bad.records.get_mut(&x).unwrap().offences = vec![1.0, 2.0, 3.0];
        assert!(bad.validate(20.0).is_err(), "offences at the step");
        let mut bad = table.clone();
        bad.records.get_mut(&x).unwrap().merits = MERIT_STEP;
        assert!(bad.validate(20.0).is_err(), "merits at the step");
        let mut bad = table.clone();
        bad.records.get_mut(&x).unwrap().enemy_since = Some(1.0);
        assert!(bad.validate(20.0).is_err(), "Enemy by events on a Neutral");
        let mut bad = table;
        bad.records.get_mut(&x).unwrap().provoked_at = Some(-1.0);
        assert!(bad.validate(20.0).is_err(), "a stamp below zero");
    }

    /// A set from every table relation to every other, under every seed, over
    /// a record with every tally pending: the step names both ends, the
    /// record is clean, only an Enemy the seed did not draw is stamped, a
    /// write of the seed's relation drops the record, and the table is one a
    /// save accepts.
    #[test]
    fn a_set_moves_any_relation_to_any_other_and_leaves_a_table_a_save_accepts() {
        const ALL: [RelationType; 3] = [
            RelationType::Ally,
            RelationType::Neutral,
            RelationType::Enemy,
        ];
        let x = civilization([0, 0, 0]);
        for seeded in ALL {
            for from in ALL {
                for to in ALL {
                    let mut table = CivilizationRelations::default();
                    table.set(x, seeded, from, 5.0);
                    table.offence(x, seeded, 6.0);
                    table.merit(x, seeded, 7.0);
                    table.provoke(x, seeded, 8.0);
                    let before = table.clone();
                    let case = format!("seed {seeded:?}, {from:?} -> {to:?}");

                    let step = table.set(x, seeded, to, 10.0);

                    assert_eq!(table.validate(10.0), Ok(()), "{case}");
                    assert_eq!(table.relation(&x, seeded), to, "{case}");
                    if from == to {
                        assert_eq!(step, None, "{case}");
                        assert_eq!(table, before, "{case}: nothing pending is cleared");
                        continue;
                    }
                    assert_eq!(
                        step,
                        Some(RelationStep {
                            civilization: x,
                            from,
                            to,
                        }),
                        "{case}"
                    );
                    assert_eq!(table.effective(&x, seeded, 10.0), to, "{case}");
                    if to == seeded {
                        assert_eq!(table.record(&x), None, "{case}: back on the seed");
                        continue;
                    }
                    let mut expected = RelationRecord::seeded(to);
                    expected.enemy_since = (to == RelationType::Enemy).then_some(10.0);
                    assert_eq!(table.record(&x), Some(&expected), "{case}");
                }
            }
        }
    }

    /// An Enemy a set made decays like one the player's offences made, and
    /// a set of the seed's own Enemy does not.
    #[test]
    fn a_set_enemy_decays_unless_the_seed_drew_it() {
        let mut table = CivilizationRelations::default();
        let x = civilization([0, 0, 0]);
        table.set(x, RelationType::Neutral, RelationType::Enemy, 10.0);
        assert!(table
            .expire(10.0 + ENEMY_DECAY_SECONDS - 1.0, |_| RelationType::Neutral)
            .is_empty());
        let steps = table.expire(10.0 + ENEMY_DECAY_SECONDS, |_| RelationType::Neutral);
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].to, RelationType::Neutral);

        let seeded_enemy = civilization([1, 0, 0]);
        table.set(seeded_enemy, RelationType::Enemy, RelationType::Ally, 10.0);
        table.set(seeded_enemy, RelationType::Enemy, RelationType::Enemy, 20.0);
        assert!(table
            .expire(20.0 + ENEMY_DECAY_SECONDS * 2.0, |_| RelationType::Enemy)
            .is_empty());
        assert_eq!(
            table.relation(&seeded_enemy, RelationType::Enemy),
            RelationType::Enemy
        );
    }

    /// Two bodies are hostile when either civilization names the other as
    /// an Enemy; a friendly or neutral neighbour and the body's own
    /// civilization are not.
    #[test]
    fn civilizations_are_hostile_only_across_an_enemy_edge() {
        let body = |node, enemies: &[[i32; 3]]| CivilizationHostility {
            civilization: civilization(node),
            enemies: enemies.iter().copied().map(civilization).collect(),
        };
        let a = body([0, 0, 0], &[[1, 0, 0]]);
        let b = body([1, 0, 0], &[[0, 0, 0]]);
        let friend = body([0, 1, 0], &[]);
        let one_sided = body([0, 0, 1], &[[0, 0, 0]]);

        assert!(
            a.hostile_to(&b) && b.hostile_to(&a),
            "an Enemy edge reads both ways"
        );
        assert!(!a.hostile_to(&friend) && !friend.hostile_to(&a));
        assert!(
            !a.hostile_to(&a.clone()),
            "a civilization is never its own enemy"
        );
        assert!(
            a.hostile_to(&one_sided) && one_sided.hostile_to(&a),
            "either body naming the other is enough"
        );
    }

    /// Steps saturate at both ends and a side maps to its relation and back.
    #[test]
    fn a_relation_steps_and_saturates_and_maps_to_a_side() {
        assert_eq!(RelationType::Ally.stepped(-1), RelationType::Neutral);
        assert_eq!(RelationType::Neutral.stepped(-1), RelationType::Enemy);
        assert_eq!(RelationType::Enemy.stepped(-1), RelationType::Enemy);
        assert_eq!(RelationType::Enemy.stepped(1), RelationType::Neutral);
        assert_eq!(RelationType::Ally.stepped(1), RelationType::Ally);
        for relation in [
            RelationType::Ally,
            RelationType::Neutral,
            RelationType::Enemy,
        ] {
            assert_eq!(RelationType::from_side(relation.side()), relation);
        }
    }
}
