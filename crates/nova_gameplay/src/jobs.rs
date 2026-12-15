//! Jobs: what a living generated station posts, what the player holds, has
//! done and has handed in, and the rules that move a job between those
//! states.
//!
//! A station's board has [`JOBS_PER_BOARD`] slots. Each slot carries a
//! posting number, the play time it was posted at and the offer it posted
//! ([`SlotPosting`], kept per station in the [`JobPostings`] session
//! resource). The offer is drawn once, when the slot posts, as a function of
//! the world seed, the station's id, the slot, the posting, the cluster
//! types of its cell, the start role's [`JobMixType`], the [`JobField`] of
//! wrecks and hostile hulls standing around it, the targets the poster
//! spawns where the field has none ([`JobSpawns`]) and the board's other
//! offers ([`station_job_offers`]); it is kept as drawn until the slot renews,
//! whatever the field does, and saved with the world. A new offer never
//! names a body a held job or another unexpired offer names
//! ([`JobPostings::named_bodies`]), so two boards never pay for one wreck or
//! one hull. An offer the player does not hold expires
//! [`JobOfferRule::offer_seconds`] of play after its stamp, or
//! [`JobOfferRule::escort_offer_seconds`] for an Escort; the open world
//! crate then posts the slot's next offer under a new [`JobId`]
//! ([`JobPostings::post`]). A held job never expires: its slot is pinned
//! until it is handed in or dropped. Dropping a held job is always free: it
//! retires its posting, its id is recorded ([`Jobs::is_dropped`]), its
//! accept is refused and its slot waits out the same window as any unheld
//! offer before the open world crate renews it, so no later body ever
//! carries the ids its bodies and their wrecks took. A paid refresh instead
//! swaps out one current, unheld, unexpired offer the player does not want
//! to wait out: docked at its station, for [`JOB_OFFER_REFRESH_FEE_CR`]
//! ([`plan_job_offer_refresh`]), it marks the slot's current posting
//! ([`JobPostings::request_paid_refresh`]), and the open world crate renews
//! it on its next board pass whatever its window says, same as a hand-in.
//! The open world crate
//! puts the board on the station root as a
//! [`JobBoard`]; the Jobs pane lists it while the player is docked there,
//! with each offer's remaining time ([`offer_deadline_text`]), and offers
//! Accept and Hand in. Both happen docked only ([`plan_job_accept`],
//! [`plan_job_hand_in`]), but for a job a hull offers in space
//! ([`JobSourceType::Hail`]): its poster is that hull, it is accepted where
//! the hull hails ([`plan_hail_accept`]), done on the dock with that hull,
//! or by a hand-in while that dock holds ([`plan_hail_hand_in`]), and paid
//! where it is done ([`plan_hail_pay`]). Every job asks something of the hull
//! ([`plan_job_hull_fit`]): the starting station's board
//! ([`StarterBoardMarker`]) draws a slot again when the hull it posts for
//! cannot do the drawn offer, so every slot posts a job that hull can do;
//! every board lists all its offers and refuses the accept of one the
//! current hull cannot do with the reason.
//!
//! Six kinds ([`JobType`]). A procurement and a recovery are ready for the
//! hand-in while the hold carries their stack ([`Jobs::is_ready`]): nothing
//! marks them, so they read not ready again when the stack leaves. The
//! other located kinds are done in the world: the open world crate watches
//! one existing event kind per type and marks the held job done
//! ([`Jobs::mark_done`]); the hand-in is refused until then. An Escort,
//! a Distress call and a Supply job put generated bodies in the world on the
//! accept ([`JobAccepted`]), named by the job ([`Job::spawned_bodies`]); so
//! do a Recover and a Neutralize the board posted with no wreck and no
//! hostile hull in reach ([`Job::spawns_target`]). The
//! dock that answers a Supply job takes the asked goods from the hold
//! ([`plan_job_supply`]); with the hold short the job stays open and the
//! world raises [`SupplyRefused`]. The item a Supply job asks for frames
//! its title, task and chip ([`SupplyFramingType`]).
//!
//! [`Jobs`] is the player's record: the jobs held, the ids done, the jobs
//! completed and each undone escort's leg ([`EscortLeg`]). It is a session resource like the chart: a world save carries
//! it, a Load puts it back, and the Map's chart view marks every held job in
//! its target's cell. It lives here because the interface cannot depend on
//! the world crates. It holds no entity: a job names bodies by
//! [`GeneratedBodyId`], so it outlives the cell that holds its poster.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use bevy::prelude::*;
use bevy_rand::prelude::WyRand;
use nova_events::prelude::{GeneratedBodyId, JobDropCauseType, Meters3};
use rand::{RngExt, SeedableRng};

use crate::{
    chart::prelude::ClusterType,
    hash::Fnv64,
    inventory::prelude::{
        cr_text, market_deals_in, GameItems, ItemCategoryType, ItemDesign, ItemDesignId,
        ItemRoleType, ItemTransferType, ShipInventory,
    },
    market::prelude::{JobOfferRule, ShipRoleType},
    station_visits::prelude::StationVisitId,
};

/// Glob-import surface: `use nova_gameplay::jobs::prelude::*`.
pub mod prelude {
    pub use super::{
        escort_raider_counts, escort_raider_size, escort_raider_weapons, is_job_post_key,
        job_reward, job_title, offer_deadline_text, plan_board_accept, plan_hail_accept,
        plan_hail_hand_in, plan_hail_pay, plan_job_accept, plan_job_hand_in, plan_job_hull_fit,
        plan_job_offer_refresh, plan_job_supply, station_job_offers, BoardAcceptRefusalType,
        EscortLeg, HailAcceptRefusalType, HailPayPlan, Job, JobAcceptRefusalType, JobAccepted,
        JobBoard, JobDone, JobDropped, JobField, JobHandInPartner, JobHandInPlan,
        JobHandInRefusalType, JobHandedIn, JobHull, JobHullFit, JobHullRefusalType, JobId,
        JobKindType, JobMixType, JobOfferRefreshPlan, JobOfferRefreshRefusalType, JobPostings,
        JobReward, JobSourceType, JobSpawns, JobType, JobWreck, Jobs, ScenarioPosting,
        ShipSizeType, SlotDraw, SlotPosting, StarterBoardMarker, SupplyFramingType,
        SupplyRefusalType, SupplyRefused, VisitPosting, ESCORT_LEG_M, ESCORT_RAIDERS_MAX,
        JOBS_PER_BOARD, JOB_LEG_M, JOB_LEG_STEP_M, JOB_OFFER_REFRESH_FEE_CR, JOB_RANGE_CR_PER_KM,
        JOB_THREAT_CR_PER_WEAPON, NEUTRALIZE_LEG_M, RECOVER_GOODS_CAP_CR, SUPPLY_MASS_CAP_G,
        VISIT_EXTRAS_MAX, VISIT_EXTRA_OFFER_SECONDS,
    };
}

/// How many jobs one station's board posts.
///
/// Agent decision 2026-10-16 for owner review: three, so the board reads at
/// a glance and a station never carries the player's whole plan.
pub const JOBS_PER_BOARD: u32 = 3;

/// The most unaccepted visit postings one station keeps beside its slots. A
/// docked visitor posts its profile's jobs in list order until the station
/// holds this many and skips the rest.
///
/// Owner decision 2026-11-02.
pub const VISIT_EXTRAS_MAX: usize = 3;

/// The play seconds an unaccepted visit posting stands: twenty minutes.
///
/// Owner decision 2026-11-02.
pub const VISIT_EXTRA_OFFER_SECONDS: f64 = 1_200.0;

/// The fewest and the most a procurement draws, both included: units of
/// the item, or lots of [`RAW_PROCURE_LOT`] for raw material.
const PROCURE_COUNT: (u32, u32) = (2, 8);
/// The units of raw material one drawn count of a board procurement asks
/// for. Ore is cheap and a mining beam cuts several units a pulse, so a
/// procurement of the drawn count alone pays less than half of what any
/// other kind pays for the same time.
const RAW_PROCURE_LOT: u32 = 4;
/// The flat fee a job adds to its base, in multiples of this many credits,
/// one to [`FEE_STEPS`] times. The poster's advancement does not scale it.
const FEE_STEP_CR: u32 = 50;
/// How many fee steps a job may add.
const FEE_STEPS: u32 = 5;
/// The least and the most cargo an escorted hauler carries, at ask, both
/// included; the reward's cargo term is a quarter of it.
const ESCORT_CARGO_CR: (u32, u32) = (300, 2_400);
/// What a recovery pays before the fee, at advancement 0.
const RECOVER_BASE_CR: u32 = 100;
/// What an escort pays before the fee, at advancement 0.
const ESCORT_BASE_CR: u32 = 200;
/// What a distress call pays before the fee, at advancement 0.
const DISTRESS_BASE_CR: u32 = 200;
/// What a supply job pays before the fee, at advancement 0.
const SUPPLY_BASE_CR: u32 = 200;
/// What a neutralize pays before the fee, at advancement 0.
const NEUTRALIZE_BASE_CR: u32 = 300;
/// What a job pays per kilometre of its leg ([`Job::leg_m`]), at
/// advancement 0.
pub const JOB_RANGE_CR_PER_KM: u32 = 30;
/// What a job pays per weapon it puts against the player
/// ([`Job::threat`]), at every advancement.
pub const JOB_THREAT_CR_PER_WEAPON: u32 = 300;
/// The most a recovery's goods term pays: the player keeps the stack, so
/// the term is a finder's fee, not the stack's worth.
pub const RECOVER_GOODS_CAP_CR: u32 = 2_000;
/// The shortest and the longest leg a distress call and a supply job draw,
/// in meters, both included, in steps of [`JOB_LEG_STEP_M`]. The open world
/// looks for a mark inside the poster's cell, so the longest is half a 32 km
/// cell: a longer leg leaves the cell from every station.
pub const JOB_LEG_M: (u32, u32) = (6_000, 16_000);
/// The shortest and the longest leg an escort draws, in meters, both
/// included, in steps of [`JOB_LEG_STEP_M`]. The raiders wait three quarters
/// along the leg and chase on a 6 km tether, and the hauler waits 2 km out,
/// clear of the largest station; on a shorter leg that tether reaches the
/// waiting hauler, and a raider follows the hauler back into the station.
/// The longest is [`JOB_LEG_M`]'s.
pub const ESCORT_LEG_M: (u32, u32) = (12_000, JOB_LEG_M.1);
/// The shortest and the longest leg a neutralize's own raider waits out, in
/// meters, both included, in steps of [`JOB_LEG_STEP_M`]. The raider chases
/// on the escort raiders' 6 km tether, so the shortest leg ends its chase
/// 2 km short of the poster. The longest is [`JOB_LEG_M`]'s.
pub const NEUTRALIZE_LEG_M: (u32, u32) = (8_000, JOB_LEG_M.1);
/// The step between two drawn legs, in meters.
pub const JOB_LEG_STEP_M: u32 = 2_000;
/// The most a supply job's goods weigh, in grams: 200 kg, two hull
/// sections of hold. Every start hull's hold takes its start kit, and the
/// lightest kit weighs 200 kg, so every start hold takes any supply stack.
pub const SUPPLY_MASS_CAP_G: u32 = 200_000;
/// The most a raw or parts item may ask per unit, in credits, to stand in a
/// supply job's pool: cheap bulk a stranded ship can use, not salvage worth
/// more than the leg.
const SUPPLY_RUN_ASK_MAX_CR: u32 = 20;
/// The most raiders one escort meets.
pub const ESCORT_RAIDERS_MAX: u32 = 3;
/// The raiders an escort meets by its poster's civilization's advancement,
/// in rising order: each band's least advancement, the least and the most
/// raiders it draws, both included, and how large each raider's hull may
/// grow. A band runs up to the next one's least advancement; the last runs
/// to 1. Owner decision 2026-11-14.
///
/// Below 0.25 a raider is about the player's start ship (27 sections, one
/// turret), so the first escort is a fair fight; the budgets grow with the
/// bands until a raider is the civilization's own scavenger. Over the base
/// parts the bands lay out 22-36, 29-64 and 46-111 sections.
const ESCORT_RAIDER_BANDS: [(f32, u32, u32, ShipSizeType); 4] = [
    (
        0.0,
        1,
        1,
        ShipSizeType::Budget {
            sections: 40,
            turrets: 1,
        },
    ),
    (
        0.25,
        1,
        2,
        ShipSizeType::Budget {
            sections: 68,
            turrets: 2,
        },
    ),
    (
        0.5,
        2,
        3,
        ShipSizeType::Budget {
            sections: 108,
            turrets: 3,
        },
    ),
    (0.75, 3, ESCORT_RAIDERS_MAX, ShipSizeType::Advancement),
];

/// How large a generated hull may grow.
///
/// Here rather than beside the generator so [`ESCORT_RAIDER_BANDS`] can
/// state a raider's budget without the world crates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShipSizeType {
    /// The advancement's own ceiling: the hull fills its clearance ceiling
    /// and the role's weapon slots grow with the advancement.
    Advancement,
    /// A smaller hull than the advancement allows, for a job that must stay
    /// a fair fight. The spine is planned to leave its fittings room under
    /// `sections`, and at most `turrets` turrets mount, one on the
    /// centreline per weapon slot. No torpedo bay or lance mounts: one
    /// torpedo from a small raider can end a fight before it starts.
    Budget {
        /// The sections the whole hull is planned to.
        sections: u32,
        /// The most turrets the hull mounts.
        turrets: u32,
    },
}

impl ShipSizeType {
    /// How many weapon slots a hull of `role` fills at `advancement` under
    /// this size: the role's own count ([`ShipRoleType::weapon_slots`]), cut
    /// to a budget's turrets.
    pub fn weapon_slots(self, role: ShipRoleType, advancement: f32) -> u32 {
        let slots = role.weapon_slots(advancement);
        match self {
            ShipSizeType::Advancement => slots,
            ShipSizeType::Budget { turrets, .. } => slots.min(turrets),
        }
    }
}

/// The identity of a posted job: the body that posted it and what posted
/// it. The poster is read off the id, never kept twice.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct JobId {
    /// The generated body that posted the job: a station for a board slot,
    /// a visit and a scenario posting, the hull that hailed for a
    /// [`JobSourceType::Hail`].
    pub poster: GeneratedBodyId,
    /// The board slot, the station visit, the scenario key or the hail that
    /// posted it.
    pub source: JobSourceType,
}

/// What posted a job: a place on a station's board, or a hull in space.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum JobSourceType {
    /// One of the board's [`JOBS_PER_BOARD`] slots. A renewed slot posts
    /// under the next posting number, so the bodies an earlier offer of the
    /// slot put in the world are never minted again.
    Slot {
        /// The slot, below [`JOBS_PER_BOARD`].
        slot: u32,
        /// The slot's posting number: zero for the slot's first offer, one
        /// more for each renewal ([`JobPostings::post`]).
        posting: u32,
    },
    /// A docked visitor's profile ([`VisitPosting`]). A visit id is never
    /// reused, so neither is this one.
    Visit {
        /// The visit that posted the job.
        visit: StationVisitId,
        /// The job's place in the visitor's profile job list.
        index: u32,
    },
    /// A scenario's `PostJob` action ([`ScenarioPosting`]). One station
    /// carries a key once: a second post under it is refused.
    Scenario {
        /// The key the scenario posted under ([`is_job_post_key`]): what
        /// the job events carry as `post_key`.
        key: String,
    },
    /// A hull that hailed the player in space and offered the job itself.
    /// No board lists it and no station pays it: the job is about the
    /// poster hull ([`Job::validate`]) and pays where it is done
    /// ([`plan_hail_pay`]).
    Hail {
        /// The hail's number in the world: the count of encounters fired
        /// before it, so one poster id and one serial are never paired
        /// twice.
        serial: u32,
    },
}

/// Whether `key` can key a scenario posting: a lowercase ASCII letter, then
/// lowercase ASCII letters, digits and `_`. The text of a [`JobId`] writes
/// the key after `#`. A slot id, a visit id and a hail id each write a `.`
/// there, and a key holds none; a slot id opens with a digit, a visit id
/// holds `_visit_` and a hail id opens with `hail.`, so the four forms
/// never read as one another.
pub fn is_job_post_key(key: &str) -> bool {
    let mut letters = key.bytes();
    letters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase())
        && letters.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

impl JobId {
    /// The id of posting `posting` of slot `slot` on `station`'s board.
    pub fn slot(station: GeneratedBodyId, slot: u32, posting: u32) -> Self {
        Self {
            poster: station,
            source: JobSourceType::Slot { slot, posting },
        }
    }

    /// The id of the job a scenario posted on `station` under `key`.
    pub fn scenario(station: GeneratedBodyId, key: impl Into<String>) -> Self {
        Self {
            poster: station,
            source: JobSourceType::Scenario { key: key.into() },
        }
    }

    /// The id of the job the hull `caller` offered on hail `serial`.
    pub fn hail(caller: GeneratedBodyId, serial: u32) -> Self {
        Self {
            poster: caller,
            source: JobSourceType::Hail { serial },
        }
    }

    /// The slot and its posting number, for a slot job; `None` for a visit
    /// posting, a scenario posting and a hail.
    pub fn slot_posting(&self) -> Option<(u32, u32)> {
        match self.source {
            JobSourceType::Slot { slot, posting } => Some((slot, posting)),
            JobSourceType::Visit { .. }
            | JobSourceType::Scenario { .. }
            | JobSourceType::Hail { .. } => None,
        }
    }

    /// The key a scenario posted the job under; `None` for a job a board
    /// slot, a visit or a hail posted.
    pub fn post_key(&self) -> Option<&str> {
        match &self.source {
            JobSourceType::Scenario { key } => Some(key),
            JobSourceType::Slot { .. }
            | JobSourceType::Visit { .. }
            | JobSourceType::Hail { .. } => None,
        }
    }

    /// Whether a hull in space offered the job, rather than a station's
    /// board: its poster is that hull.
    pub fn is_hail(&self) -> bool {
        matches!(self.source, JobSourceType::Hail { .. })
    }

    /// The id of the same slot's next posting.
    ///
    /// # Panics
    ///
    /// On a visit posting, a scenario posting or a hail, which has no slot
    /// to renew.
    pub fn next_posting(&self) -> Self {
        let (slot, posting) = self
            .slot_posting()
            .unwrap_or_else(|| panic!("JobId renews '{self}', which is no slot posting"));
        Self::slot(self.poster.clone(), slot, posting + 1)
    }

    /// The id of body `index` of the kind `part` this job puts in the world:
    /// in the poster's cell, under the stem
    /// `<station stem>_job_<slot>_<posting>_<part>`.
    ///
    /// # Panics
    ///
    /// On a visit posting, a scenario posting or a hail: [`Job::validate`]
    /// refuses a visit or scenario job that puts a body in the world, and a
    /// hail job names its poster, which stands already.
    fn spawned_body(&self, part: &str, index: u32) -> GeneratedBodyId {
        let (slot, posting) = self.slot_posting().unwrap_or_else(|| {
            panic!("the job '{self}' holds no slot, so it puts no body in the world")
        });
        GeneratedBodyId::new(
            self.poster.origin,
            format!("{}_job_{slot}_{posting}_{part}", self.poster.stem),
            index,
        )
    }

    /// Every body id an offer under this id could have put in the world,
    /// whatever its kind: the hauler, [`ESCORT_RAIDERS_MAX`] raiders, of
    /// which the first is also a neutralize's own raider, the caller and a
    /// recovery's own wreck. A renewal takes the live ones out of the world
    /// first. None for a visit posting and a scenario posting, which only
    /// procure, and none for a hail, whose caller stood before the offer.
    pub fn possible_bodies(&self) -> Vec<GeneratedBodyId> {
        if self.slot_posting().is_none() {
            return Vec::new();
        }
        std::iter::once(self.spawned_body("hauler", 0))
            .chain((0..ESCORT_RAIDERS_MAX).map(|index| self.spawned_body("raider", index)))
            .chain(std::iter::once(self.spawned_body("caller", 0)))
            .chain(std::iter::once(self.spawned_body("wreck", 0)))
            .collect()
    }
}

impl fmt::Display for JobId {
    /// `<station id>#<slot>.<posting>` for a slot job,
    /// `<station id>#<visit id>.<index>` for a visit posting,
    /// `<station id>#<key>` for a scenario posting,
    /// `<hull id>#hail.<serial>` for a hail.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.source {
            JobSourceType::Slot { slot, posting } => {
                write!(formatter, "{}#{slot}.{posting}", self.poster)
            }
            JobSourceType::Visit { visit, index } => {
                write!(formatter, "{}#{visit}.{index}", self.poster)
            }
            JobSourceType::Scenario { key } => write!(formatter, "{}#{key}", self.poster),
            JobSourceType::Hail { serial } => write!(formatter, "{}#hail.{serial}", self.poster),
        }
    }
}

/// One slot of a station's board: which posting it is on, when, in play
/// seconds, that posting went up, the offer it posted and whether a paid
/// refresh was requested for it.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SlotPosting {
    /// The posting number, zero for the first offer.
    pub posting: u32,
    /// The [`crate::clock::WorldClock`] reading when the posting went up.
    pub posted_at: f64,
    /// The offer the slot posted on this posting, as drawn: it stands
    /// unchanged until the slot renews, whatever the world around it does.
    pub offer: Job,
    /// Whether the player paid this posting's station to cancel the held
    /// job it carries ([`JobPostings::request_paid_refresh`]): the slot
    /// renews on the open world crate's next board pass whatever its
    /// window says, same as a hand-in. Always `false` on a fresh posting;
    /// `JobPostings::post` resets it on a renewal.
    pub paid_refresh_requested: bool,
}

impl SlotPosting {
    /// The play seconds the offer has left at `now` under `rule`: zero or
    /// below once it expired. Escort offers use the escort window. The stamp
    /// is taken off `now` first, so a read on the posting frame gives the
    /// whole window exactly, with no rounding residue from the sum.
    pub fn remaining(&self, rule: JobOfferRule, now: f64) -> f64 {
        let seconds = if matches!(self.offer.kind, JobType::Escort { .. }) {
            rule.escort_offer_seconds
        } else {
            rule.offer_seconds
        };
        (self.posted_at - now) + f64::from(seconds)
    }

    /// Whether the offer's window has passed at `now`: it has nothing left.
    pub fn is_expired(&self, rule: JobOfferRule, now: f64) -> bool {
        self.remaining(rule, now) <= 0.0
    }
}

/// A job a docked visitor posted beside a station's slots, and when.
///
/// It never takes a slot. Unaccepted, it stands until
/// [`VISIT_EXTRA_OFFER_SECONDS`] of play pass or a slot of its station
/// renews because its window passed ([`JobPostings::retire_visit_postings`]),
/// whichever comes first. Accepted, it stands while the player holds it.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct VisitPosting {
    /// The [`crate::clock::WorldClock`] reading when the visitor posted it.
    pub posted_at: f64,
    /// The job, under a [`JobSourceType::Visit`] id.
    pub offer: Job,
}

impl VisitPosting {
    /// The play seconds the unaccepted posting has left at `now`: zero or
    /// below once it expired.
    pub fn remaining(&self, now: f64) -> f64 {
        (self.posted_at - now) + VISIT_EXTRA_OFFER_SECONDS
    }
}

/// A job a scenario's `PostJob` action posted beside a station's slots, and
/// when.
///
/// It never takes a slot and has no window: no slot renewal and no clock
/// takes it off the board. It stands until the player hands it in or drops
/// it ([`JobPostings::retire_scenario_postings`]).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ScenarioPosting {
    /// The [`crate::clock::WorldClock`] reading when the scenario posted it.
    pub posted_at: f64,
    /// The job, under a [`JobSourceType::Scenario`] id.
    pub offer: Job,
}

/// Every station's postings: the posting number, the play-time stamp and
/// the offer of each of the [`JOBS_PER_BOARD`] slots of every board the
/// open world has posted, and the [`VisitPosting`]s docked visitors and the
/// [`ScenarioPosting`]s a scenario added beside them. A session resource
/// like [`Jobs`]: a world save carries it, a Load puts it back, and it is
/// cleared with the chart.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct JobPostings {
    boards: BTreeMap<GeneratedBodyId, Vec<SlotPosting>>,
    visits: BTreeMap<GeneratedBodyId, Vec<VisitPosting>>,
    // Absent from every save written before scenarios could post, and left
    // out of a save that holds none, so those saves read and write as before.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    scenario: BTreeMap<GeneratedBodyId, Vec<ScenarioPosting>>,
}

impl JobPostings {
    /// Whether no board has been posted and no visitor or scenario posted a
    /// job.
    pub fn is_empty(&self) -> bool {
        self.boards.is_empty() && self.visits.is_empty() && self.scenario.is_empty()
    }

    /// Forget every board, every visit posting and every scenario posting.
    pub fn clear(&mut self) {
        self.boards.clear();
        self.visits.clear();
        self.scenario.clear();
    }

    /// The scenario postings of `station`, in posting order.
    pub fn scenario_postings(&self, station: &GeneratedBodyId) -> &[ScenarioPosting] {
        self.scenario.get(station).map_or(&[], Vec::as_slice)
    }

    /// The scenario posting `id`, while it stands.
    pub fn scenario_posting(&self, id: &JobId) -> Option<&ScenarioPosting> {
        self.scenario_postings(&id.poster)
            .iter()
            .find(|posting| posting.offer.id == *id)
    }

    /// Post `offer`, a scenario's job, at `now`.
    ///
    /// # Panics
    ///
    /// When `offer` is no scenario job or is posted already: the `PostJob`
    /// action refuses a key its station carries before it posts.
    pub fn post_scenario(&mut self, offer: Job, now: f64) {
        assert!(
            matches!(offer.id.source, JobSourceType::Scenario { .. }),
            "JobPostings posts '{}' as a scenario job",
            offer.id
        );
        assert!(
            self.scenario_posting(&offer.id).is_none(),
            "JobPostings posts the scenario job '{}' twice",
            offer.id
        );
        self.scenario
            .entry(offer.id.poster.clone())
            .or_default()
            .push(ScenarioPosting {
                posted_at: now,
                offer,
            });
    }

    /// Take every scenario posting the player completed or dropped off the
    /// board. One the player holds or has not accepted stands. Gives back
    /// the ids that went.
    pub fn retire_scenario_postings(&mut self, jobs: &Jobs) -> Vec<JobId> {
        let mut gone = Vec::new();
        self.scenario.retain(|_, postings| {
            postings.retain(|posting| {
                let id = &posting.offer.id;
                let over = jobs.is_completed(id) || jobs.is_dropped(id);
                if over {
                    gone.push(id.clone());
                }
                !over
            });
            !postings.is_empty()
        });
        gone
    }

    /// Whether the station still offers the unheld job `id` at `now` under
    /// `rule`: its slot or its visit posting stands inside its window, or
    /// its scenario posting stands. Never for a hail: no board carries one.
    pub fn offers(&self, id: &JobId, rule: JobOfferRule, now: f64) -> bool {
        match id.source {
            JobSourceType::Slot { .. } | JobSourceType::Visit { .. } => self
                .remaining(id, rule, now)
                .is_some_and(|remaining| remaining > 0.0),
            JobSourceType::Scenario { .. } => self.scenario_posting(id).is_some(),
            JobSourceType::Hail { .. } => false,
        }
    }

    /// The visit postings of `station`, in posting order.
    pub fn visit_postings(&self, station: &GeneratedBodyId) -> &[VisitPosting] {
        self.visits.get(station).map_or(&[], Vec::as_slice)
    }

    /// The visit posting `id`, while it stands.
    pub fn visit_posting(&self, id: &JobId) -> Option<&VisitPosting> {
        self.visit_postings(&id.poster)
            .iter()
            .find(|posting| posting.offer.id == *id)
    }

    /// The play seconds the unheld offer `id` has left at `now` under
    /// `rule`, while its slot or its visit posting stands. `None` for a
    /// scenario posting, which has no window ([`JobPostings::offers`]), and
    /// for a hail, whose window its encounter keeps.
    pub fn remaining(&self, id: &JobId, rule: JobOfferRule, now: f64) -> Option<f64> {
        match id.source {
            JobSourceType::Slot { .. } => self.slot(id).map(|slot| slot.remaining(rule, now)),
            JobSourceType::Visit { .. } => {
                self.visit_posting(id).map(|posting| posting.remaining(now))
            }
            JobSourceType::Scenario { .. } | JobSourceType::Hail { .. } => None,
        }
    }

    /// How many visit postings of `station` the player neither holds,
    /// completed nor dropped: the ones [`VISIT_EXTRAS_MAX`] counts.
    pub fn open_visit_postings(&self, station: &GeneratedBodyId, jobs: &Jobs) -> usize {
        self.visit_postings(station)
            .iter()
            .filter(|posting| is_open(jobs, &posting.offer.id))
            .count()
    }

    /// Post `offer`, a docked visitor's job, at `now`.
    ///
    /// # Panics
    ///
    /// When `offer` is no visit job or is posted already: a visit posts its
    /// jobs once, at its capture.
    pub fn post_visit(&mut self, offer: Job, now: f64) {
        assert!(
            matches!(offer.id.source, JobSourceType::Visit { .. }),
            "JobPostings posts '{}' as a visit job",
            offer.id
        );
        assert!(
            self.visit_posting(&offer.id).is_none(),
            "JobPostings posts the visit job '{}' twice",
            offer.id
        );
        self.visits
            .entry(offer.id.poster.clone())
            .or_default()
            .push(VisitPosting {
                posted_at: now,
                offer,
            });
    }

    /// Take every visit posting of `station` the player does not hold off
    /// the board, as a slot of the station renews at `now` because its
    /// window passed. A posting from `now` stands: the visit that docked
    /// this frame posted it after the window passed. Gives back how many
    /// went.
    pub fn retire_visit_postings(
        &mut self,
        station: &GeneratedBodyId,
        jobs: &Jobs,
        now: f64,
    ) -> usize {
        let Some(postings) = self.visits.get_mut(station) else {
            return 0;
        };
        let before = postings.len();
        postings.retain(|posting| posting.posted_at >= now || jobs.holds(&posting.offer.id));
        let retired = before - postings.len();
        if postings.is_empty() {
            self.visits.remove(station);
        }
        retired
    }

    /// Take every visit posting off the board that is over at `now`: one
    /// the player completed or dropped, and one the player does not hold
    /// whose [`VISIT_EXTRA_OFFER_SECONDS`] passed. A held one stands.
    /// Gives back the ids that went.
    pub fn expire_visit_postings(&mut self, jobs: &Jobs, now: f64) -> Vec<JobId> {
        let mut gone = Vec::new();
        self.visits.retain(|_, postings| {
            postings.retain(|posting| {
                let id = &posting.offer.id;
                let stands = jobs.holds(id) || (is_open(jobs, id) && posting.remaining(now) > 0.0);
                if !stands {
                    gone.push(id.clone());
                }
                stands
            });
            !postings.is_empty()
        });
        gone
    }

    /// The slots of `station`'s board, if it has posted.
    pub fn board(&self, station: &GeneratedBodyId) -> Option<&[SlotPosting]> {
        self.boards.get(station).map(Vec::as_slice)
    }

    /// The slot the job `id` was posted in, if its station has posted and
    /// the slot is still on that posting.
    pub fn slot(&self, id: &JobId) -> Option<&SlotPosting> {
        let (slot, posting) = id.slot_posting()?;
        self.board(&id.poster)?
            .get(slot as usize)
            .filter(|standing| standing.posting == posting)
    }

    /// Request a paid refresh of the slot that posted `id`: the open world
    /// crate renews it on its next board pass whatever its window says,
    /// same as a hand-in. The caller pays the station and deletes the
    /// unheld offer itself; this only marks the slot. [`JobPostings::post`]
    /// resets the mark on the slot's next renewal, so it never outlives the
    /// posting it was asked for.
    ///
    /// # Panics
    ///
    /// When `id` is a visit posting, `id`'s station has no board, or `id`
    /// names a slot or posting that board does not carry: the caller
    /// refreshes a posting its own board still shows ([`JobPostings::slot`]),
    /// never a forged id.
    pub fn request_paid_refresh(&mut self, id: &JobId) {
        let (slot, posting) = id
            .slot_posting()
            .unwrap_or_else(|| panic!("JobPostings refreshes '{id}', which holds no slot"));
        let slots = self
            .boards
            .get_mut(&id.poster)
            .unwrap_or_else(|| panic!("JobPostings refreshes '{id}', whose station has no board"));
        let standing = slots
            .get_mut(slot as usize)
            .unwrap_or_else(|| panic!("JobPostings refreshes '{id}', off the board"));
        assert_eq!(
            standing.posting, posting,
            "JobPostings refreshes '{id}' but the slot is on posting {}",
            standing.posting
        );
        standing.paid_refresh_requested = true;
    }

    /// Post `offers` at `now`, all of one station: a station with no board
    /// takes [`JOBS_PER_BOARD`] offers, one per slot in slot order, each on
    /// its first posting; a posted station takes each offer on its slot's
    /// next posting, and its other slots stand.
    ///
    /// # Panics
    ///
    /// On any other shape: the caller posts what [`station_job_offers`] drew
    /// for the ids it renews.
    pub fn post(&mut self, offers: Vec<Job>, now: f64) {
        let station = offers
            .first()
            .expect("JobPostings posts no offer")
            .id
            .poster
            .clone();
        let Some(slots) = self.boards.get_mut(&station) else {
            assert!(
                offers.len() == JOBS_PER_BOARD as usize
                    && offers
                        .iter()
                        .enumerate()
                        .all(|(slot, offer)| offer.id
                            == JobId::slot(station.clone(), slot as u32, 0)),
                "JobPostings opens '{station}' with offers other than its first postings"
            );
            let slots = offers
                .into_iter()
                .map(|offer| SlotPosting {
                    posting: 0,
                    posted_at: now,
                    offer,
                    paid_refresh_requested: false,
                })
                .collect();
            self.boards.insert(station, slots);
            return;
        };
        for offer in offers {
            assert_eq!(
                offer.id.poster, station,
                "JobPostings posts '{}' beside '{station}'",
                offer.id
            );
            let (slot, posting) = offer
                .id
                .slot_posting()
                .unwrap_or_else(|| panic!("JobPostings posts '{}' on a slot", offer.id));
            let standing = slots
                .get_mut(slot as usize)
                .unwrap_or_else(|| panic!("JobPostings posts '{}' off the board", offer.id));
            assert_eq!(
                posting,
                standing.posting + 1,
                "JobPostings posts '{}' but the slot is on posting {}",
                offer.id,
                standing.posting
            );
            *standing = SlotPosting {
                posting,
                posted_at: now,
                offer,
                paid_refresh_requested: false,
            };
        }
    }

    /// Every body a new offer must not name at `now` under `rule`: what each
    /// job held in `jobs` is about and every body it put in the world, and
    /// what each offer on every board is about while its window stands and
    /// the player has not handed it in or dropped it.
    pub fn named_bodies(
        &self,
        rule: JobOfferRule,
        now: f64,
        jobs: &Jobs,
    ) -> BTreeSet<GeneratedBodyId> {
        let held = jobs.held().iter().flat_map(|job| {
            job.located_body()
                .cloned()
                .into_iter()
                .chain(job.spawned_bodies())
        });
        let offered = self
            .boards
            .values()
            .flatten()
            .filter(|slot| {
                let id = &slot.offer.id;
                !slot.is_expired(rule, now) && !jobs.is_completed(id) && !jobs.is_dropped(id)
            })
            .filter_map(|slot| slot.offer.located_body().cloned());
        held.chain(offered).collect()
    }

    /// Every item id a posted offer names.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> + '_ {
        self.boards
            .values()
            .flatten()
            .flat_map(|slot| slot.offer.item_ids())
            .chain(
                self.visits
                    .values()
                    .flatten()
                    .flat_map(|posting| posting.offer.item_ids()),
            )
            .chain(
                self.scenario
                    .values()
                    .flatten()
                    .flat_map(|posting| posting.offer.item_ids()),
            )
    }

    /// Every visit posting, in station order.
    pub fn each_visit_posting(&self) -> impl Iterator<Item = &VisitPosting> + '_ {
        self.visits.values().flatten()
    }

    /// Refuse a record a Load could not have built: a board with other than
    /// [`JOBS_PER_BOARD`] slots, a stamp that is not finite or stands ahead
    /// of the clock at `clock_seconds`, an offer that is not its slot's
    /// posting or that [`Job::validate`] refuses, or a visit or scenario
    /// posting listed twice or under another station. A held job is not read
    /// against its slot: it stands by its own rules ([`Jobs::validate`])
    /// after its posting expires or its slot renews.
    pub fn validate(&self, clock_seconds: f64) -> Result<(), String> {
        for (station, slots) in &self.boards {
            if slots.len() != JOBS_PER_BOARD as usize {
                return Err(format!(
                    "the postings of '{station}' hold {} slot(s), not {JOBS_PER_BOARD}",
                    slots.len()
                ));
            }
            for (index, slot) in slots.iter().enumerate() {
                if !slot.posted_at.is_finite() || slot.posted_at > clock_seconds {
                    return Err(format!(
                        "the postings of '{station}' stamp slot {index} at {} s of play but the \
                         clock reads {clock_seconds} s",
                        slot.posted_at
                    ));
                }
                let id = JobId::slot(station.clone(), index as u32, slot.posting);
                if slot.offer.id != id {
                    return Err(format!(
                        "the postings of '{station}' post '{}' on slot {index}, posting {}",
                        slot.offer.id, slot.posting
                    ));
                }
                slot.offer.validate()?;
            }
        }
        for (station, postings) in &self.visits {
            if postings.is_empty() {
                return Err(format!("the visit postings of '{station}' are empty"));
            }
            for (index, posting) in postings.iter().enumerate() {
                let id = &posting.offer.id;
                if id.poster != *station || !matches!(id.source, JobSourceType::Visit { .. }) {
                    return Err(format!(
                        "the visit postings of '{station}' hold '{id}', no visit job of it"
                    ));
                }
                if !posting.posted_at.is_finite()
                    || posting.posted_at < 0.0
                    || posting.posted_at > clock_seconds
                {
                    return Err(format!(
                        "the visit posting '{id}' is stamped at {} s of play but the clock \
                         reads {clock_seconds} s",
                        posting.posted_at
                    ));
                }
                if postings[..index].iter().any(|other| other.offer.id == *id) {
                    return Err(format!(
                        "the visit postings of '{station}' hold '{id}' twice"
                    ));
                }
                posting.offer.validate()?;
            }
        }
        for (station, postings) in &self.scenario {
            if postings.is_empty() {
                return Err(format!("the scenario postings of '{station}' are empty"));
            }
            for (index, posting) in postings.iter().enumerate() {
                let id = &posting.offer.id;
                if id.poster != *station || id.post_key().is_none() {
                    return Err(format!(
                        "the scenario postings of '{station}' hold '{id}', no scenario job of it"
                    ));
                }
                if !posting.posted_at.is_finite()
                    || posting.posted_at < 0.0
                    || posting.posted_at > clock_seconds
                {
                    return Err(format!(
                        "the scenario posting '{id}' is stamped at {} s of play but the clock \
                         reads {clock_seconds} s",
                        posting.posted_at
                    ));
                }
                if postings[..index].iter().any(|other| other.offer.id == *id) {
                    return Err(format!(
                        "the scenario postings of '{station}' hold '{id}' twice"
                    ));
                }
                posting.offer.validate()?;
            }
        }
        Ok(())
    }
}

/// Whether the player neither holds, completed nor dropped the job `id`.
fn is_open(jobs: &Jobs, id: &JobId) -> bool {
    !jobs.holds(id) && !jobs.is_completed(id) && !jobs.is_dropped(id)
}

/// Which kinds a start role's boards lean to. Authored on the start role;
/// the board draws each slot's kind by the mix's weights ([`JobMixType::weights`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum JobMixType {
    /// Procurements and supply jobs, no fight: the industrial start.
    Mining,
    /// Recoveries off wrecks: the scavenger start.
    Salvage,
    /// Supply jobs and procurements with a rare escort: the transport
    /// start, and a generated scenario that runs with no session.
    Trade,
    /// Neutralizes first, then every kind but a supply job: the bounty
    /// hunter start.
    Bounty,
    /// Escorts and neutralizes: the military start.
    Patrol,
    /// Neutralizes and recoveries: the pirate start.
    Raid,
}

/// The six kinds, for the weighted draw. Public so a board census can name
/// the kind a slot drew before the starter board draws it again
/// ([`SlotDraw::kind`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum JobKindType {
    /// A procurement.
    Procure,
    /// A recovery off a wreck of the field, or off the job's own.
    Recover,
    /// An escort of a hauler.
    Escort,
    /// A distress call.
    Distress,
    /// A neutralize of a hostile hull of the field, or of the job's own
    /// raider.
    Neutralize,
    /// A supply job.
    Supply,
}

impl JobKindType {
    /// Every kind, in the order [`JobMixType::weights`] lists them.
    pub const ALL: [Self; 6] = [
        Self::Procure,
        Self::Recover,
        Self::Escort,
        Self::Distress,
        Self::Neutralize,
        Self::Supply,
    ];
}

/// The kind `pick` lands on among `weights`, in [`JobKindType::ALL`] order:
/// each kind takes a run of the picks as long as its weight, so a kind of
/// weight zero takes none. `None` when every weight is zero.
fn pick_kind(weights: [u32; 6], pick: u32) -> Option<JobKindType> {
    let total: u32 = weights.iter().sum();
    let mut at = pick.checked_rem(total)?;
    for (kind, weight) in JobKindType::ALL.into_iter().zip(weights) {
        if at < weight {
            return Some(kind);
        }
        at -= weight;
    }
    unreachable!("the pick is below the weight total")
}

impl JobMixType {
    /// Every mix, in declaration order.
    pub const ALL: [Self; 6] = [
        Self::Mining,
        Self::Salvage,
        Self::Trade,
        Self::Bounty,
        Self::Patrol,
        Self::Raid,
    ];

    /// The draw weight of each kind, in [`JobKindType`] order: Procure,
    /// Recover, Escort, Distress, Neutralize, Supply. A kind of weight zero
    /// is never drawn: an unarmed start's mix holds no fight. Every mix
    /// keeps a procurement, the one kind any hull with a hold can do.
    pub const fn weights(self) -> [u32; 6] {
        match self {
            JobMixType::Mining => [5, 1, 0, 2, 0, 4],
            JobMixType::Salvage => [1, 6, 1, 2, 1, 1],
            JobMixType::Trade => [3, 1, 1, 2, 0, 5],
            JobMixType::Bounty => [2, 2, 2, 2, 4, 0],
            JobMixType::Patrol => [2, 0, 4, 1, 3, 2],
            JobMixType::Raid => [1, 5, 0, 1, 4, 1],
        }
    }

    /// Draw a kind off `rng` by this mix's weights.
    fn draw(self, rng: &mut WyRand) -> JobKindType {
        let weights = self.weights();
        let total: u32 = weights.iter().sum();
        pick_kind(weights, rng.random_range(0..total)).expect("every mix weighs a procurement")
    }
}

/// What a job asks the player to do.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub enum JobType {
    /// Bring `count` of `item` to the posting station. The hand-in takes the
    /// units out of the player's hold; the station consumes them.
    Procure {
        /// The item wanted.
        item: ItemDesignId,
        /// How many units, above zero.
        count: u32,
    },
    /// Take `count` units of `item` off the derelict `wreck` into the hold.
    /// Only units taken off that wreck while the job is held count
    /// ([`Jobs::recovered`]): units the hold carried before the accept,
    /// bought or taken off any other body do not. Ready while
    /// [`Jobs::recovered`] reaches `count` ([`Jobs::is_ready`]), docked with
    /// the wreck or not; the hand-in asks the same again, so taken units
    /// sold or jettisoned before it count no more. The wreck stands in the
    /// field when the board posts, or, with none in reach, is the job's own,
    /// which the accept puts in the world ([`Job::spawns_target`]).
    Recover {
        /// The derelict that holds the stack.
        wreck: GeneratedBodyId,
        /// What the wreck is called, for the title.
        wreck_name: String,
        /// The item to take.
        item: ItemDesignId,
        /// The stack's units when the board posted, above zero.
        count: u32,
    },
    /// Escort the hauler the accept puts beside the poster to its mark, a
    /// leg into the poster's cell, past the `raiders` lying in wait on the
    /// way. Done when the hauler's helm order completes; a hauler
    /// neutralized or destroyed on the way drops the job.
    Escort {
        /// The hauler's id.
        hauler: GeneratedBodyId,
        /// What its hold is worth at ask, above zero.
        cargo_cr: u32,
        /// The raiders lying in wait, drawn at posting by the poster's
        /// civilization's advancement ([`draw_escort_raiders`]): from one
        /// to [`ESCORT_RAIDERS_MAX`].
        raiders: u32,
    },
    /// Answer the call the accept puts in the world: a neutral derelict
    /// civilian hull. Done on the dock with it; a caller neutralized or
    /// destroyed before the dock drops the job. The caller of a hail job is
    /// the hull that hailed, which stands before the accept.
    Distress {
        /// The caller's id.
        caller: GeneratedBodyId,
    },
    /// Neutralize or destroy the hostile `hull`. The hull stands in the
    /// field when the board posts, or, with none in reach, is the job's own
    /// raider, which the accept puts in the world ([`Job::spawns_target`]).
    Neutralize {
        /// The hull's id.
        hull: GeneratedBodyId,
        /// What the hull is called, for the title.
        hull_name: String,
    },
    /// Bring `count` of `item` to the caller the accept puts in the world: a
    /// neutral derelict civilian hull. Done on the player's dock with it
    /// while the hold carries the whole stack, which the dock takes and
    /// destroys ([`plan_job_supply`]); a dock with the hold short leaves the
    /// job open. A caller neutralized or destroyed before the dock drops the
    /// job. The item frames the job ([`SupplyFramingType`]). The caller of a
    /// hail job is the hull that hailed, which stands before the accept.
    Supply {
        /// The caller's id.
        caller: GeneratedBodyId,
        /// The item the caller asks for.
        item: ItemDesignId,
        /// How many units, above zero.
        count: u32,
    },
}

impl JobType {
    /// The kind's verb: what its objective chip reads. A supply job's chip
    /// uses its framing verb instead.
    pub const fn label(&self) -> &'static str {
        match self {
            JobType::Procure { .. } => "Bring",
            JobType::Recover { .. } => "Recover",
            JobType::Escort { .. } => "Escort",
            JobType::Distress { .. } => "Answer",
            JobType::Neutralize { .. } => "Neutralize",
            JobType::Supply { .. } => "Supply",
        }
    }

    /// The kind's name, which is its variant's: what a scenario event's
    /// `kind` field carries.
    pub const fn name(&self) -> &'static str {
        match self {
            JobType::Procure { .. } => "Procure",
            JobType::Recover { .. } => "Recover",
            JobType::Escort { .. } => "Escort",
            JobType::Distress { .. } => "Distress",
            JobType::Neutralize { .. } => "Neutralize",
            JobType::Supply { .. } => "Supply",
        }
    }

    /// The kind's player-facing name: the Jobs Type cell and the Map job
    /// tag. It differs from [`JobType::name`], which scenario events key on.
    pub const fn display_name(&self) -> &'static str {
        match self {
            JobType::Procure { .. } => "Delivery",
            JobType::Recover { .. } => "Salvage",
            JobType::Escort { .. } => "Escort",
            JobType::Distress { .. } => "Distress",
            JobType::Neutralize { .. } => "Bounty",
            JobType::Supply { .. } => "Supply",
        }
    }

    /// Whether the kind is done at the hand-in by the goods in the hold,
    /// rather than in the world before it.
    pub const fn is_procurement(&self) -> bool {
        matches!(self, JobType::Procure { .. })
    }
}

/// How a supply job reads, by the item it asks for: the title, the task and
/// the verb on the caller's chip. The medkit role item frames a rescue
/// first, since a medkit files under Repair beside the hull plate; every
/// other item frames by its category.
///
/// Owner decision 2026-11-13.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupplyFramingType {
    /// Medkits for an injured crew ([`ItemRoleType::Medkit`]).
    Rescue,
    /// Food for a crew out of it ([`ItemCategoryType::Food`]).
    Resupply,
    /// Ammunition for empty magazines ([`ItemCategoryType::Ammo`]).
    Rearm,
    /// Repair stock other than a medkit for a breached hull
    /// ([`ItemCategoryType::Repair`]).
    Repair,
    /// Raw material, refined material or parts, the plain run
    /// ([`ItemCategoryType::Raw`], [`ItemCategoryType::Material`],
    /// [`ItemCategoryType::Parts`]). A board never draws contraband for a
    /// supply job ([`station_job_offers`]); were one named, it would read
    /// as a plain run too.
    SupplyRun,
}

impl SupplyFramingType {
    /// Every framing, in the order a board's draw picks among them.
    pub const ALL: [Self; 5] = [
        Self::Rescue,
        Self::Resupply,
        Self::Rearm,
        Self::Repair,
        Self::SupplyRun,
    ];

    /// The framing of a supply job that asks for `design`.
    pub fn of(design: &ItemDesign) -> Self {
        if design.id.as_str() == ItemRoleType::Medkit.id() {
            return Self::Rescue;
        }
        match design.category {
            ItemCategoryType::Food => Self::Resupply,
            ItemCategoryType::Ammo => Self::Rearm,
            ItemCategoryType::Repair => Self::Repair,
            ItemCategoryType::Raw
            | ItemCategoryType::Material
            | ItemCategoryType::Parts
            | ItemCategoryType::Contraband
            | ItemCategoryType::Research => Self::SupplyRun,
        }
    }

    /// The verb the caller's objective chip reads while the job is undone.
    pub const fn verb(self) -> &'static str {
        match self {
            Self::Rescue => "Rescue",
            Self::Resupply => "Resupply",
            Self::Rearm => "Rearm",
            Self::Repair => "Repair",
            Self::SupplyRun => "Supply",
        }
    }

    /// The job's title for `count` of the item called `name`:
    /// `Rescue a stranded crew with 3 Medkit`.
    pub fn title(self, count: u32, name: &str) -> String {
        let whom = match self {
            Self::Rescue => "a stranded crew",
            Self::Resupply | Self::Rearm | Self::Repair | Self::SupplyRun => "a stranded ship",
        };
        format!("{} {whom} with {count} {name}", self.verb())
    }

    /// What the player does before the hand-in, for `count` of the item
    /// called `name`.
    pub fn task(self, count: u32, name: &str) -> String {
        let why = match self {
            Self::Rescue => "for its injured crew",
            Self::Resupply => "to feed its crew",
            Self::Rearm => "to refill its magazines",
            Self::Repair => "to patch its breached hull",
            Self::SupplyRun => "to get it under way",
        };
        format!("Dock with the stranded caller with {count} {name} in your cargo {why}.")
    }
}

/// One job: posted on a board, held by the player, or completed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Job {
    /// Its identity: the poster and what posted it there.
    pub id: JobId,
    /// What it asks.
    pub kind: JobType,
    /// Where the job ends: the poster. A station job hands in there; a hail
    /// job is done and paid on the dock with it.
    pub target: GeneratedBodyId,
    /// How far the work lies from the poster when the board posts, in
    /// meters: the drawn leg of an escort ([`ESCORT_LEG_M`]), a distress
    /// call, a supply job and a recovery's own wreck ([`JOB_LEG_M`]) and a
    /// neutralize's own raider ([`NEUTRALIZE_LEG_M`]), the way to the wreck
    /// of a recovery or the hull of a neutralize that stands in the field.
    /// Zero for a procurement.
    pub leg_m: u32,
    /// The weapons the job puts against the player when the board posts: an
    /// escort's raiders times the weapons of each
    /// ([`escort_raider_weapons`]), the same for a neutralize's own raider,
    /// a field hull's live weapon sections. Zero for every other kind.
    pub threat: u32,
    /// What the poster pays on the hand-in, by term; the total is above
    /// zero.
    pub reward: JobReward,
}

/// What a job pays, by term. The hand-in pays [`JobReward::total_cr`], the
/// one figure the Jobs pane shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct JobReward {
    /// The kind's base at the poster's advancement, plus the fee. An
    /// authored reward is this term alone ([`JobReward::flat`]).
    pub base_cr: u32,
    /// The share of the goods the job moves: a procurement's or a supply
    /// job's stack, an escort's cargo, a recovery's stack.
    pub goods_cr: u32,
    /// The pay for the job's leg ([`Job::leg_m`]).
    pub range_cr: u32,
    /// The pay for the weapons the job puts against the player
    /// ([`Job::threat`]).
    pub threat_cr: u32,
}

impl JobReward {
    /// An authored reward of `cr`: one flat figure, with no goods, range or
    /// threat term. What a visit profile's job and a scenario's `PostJob`
    /// pay.
    pub const fn flat(cr: u32) -> Self {
        Self {
            base_cr: cr,
            goods_cr: 0,
            range_cr: 0,
            threat_cr: 0,
        }
    }

    /// What the hand-in pays: the terms summed, saturating at a credit
    /// balance.
    pub const fn total_cr(&self) -> u32 {
        self.base_cr
            .saturating_add(self.goods_cr)
            .saturating_add(self.range_cr)
            .saturating_add(self.threat_cr)
    }
}

/// What a job of `kind` pays, by term, posted by a station whose
/// civilization has `advancement`, with a leg of `leg_m` meters, `threat`
/// weapons against the player and a drawn fee of `fee_cr`. The one rule
/// every board offer is priced by.
///
/// The advancement factor is `A = 1 + 2 x advancement`: 1 at the start
/// rings, 3 at full advancement.
///
/// - Base: the kind's base times `A`, plus `fee_cr` once. The bases are 0
///   for a procurement, [`RECOVER_BASE_CR`], [`ESCORT_BASE_CR`],
///   [`DISTRESS_BASE_CR`], [`SUPPLY_BASE_CR`] and [`NEUTRALIZE_BASE_CR`].
///   The fee is not scaled.
/// - Goods: a procurement's and a supply job's stack at its reference ask
///   times 3/2; a quarter of an escort's cargo; half a recovery's stack at
///   its reference ask, at most [`RECOVER_GOODS_CAP_CR`]. Advancement does
///   not scale it: the catalog's prices already carry the goods' worth.
/// - Range: [`JOB_RANGE_CR_PER_KM`] times `A` per kilometre of `leg_m`.
/// - Threat: [`JOB_THREAT_CR_PER_WEAPON`] per weapon of `threat`, not
///   scaled.
///
/// Rounding: the scaled base and the range term round to the nearest whole
/// credit; a goods share rounds down. Every term saturates at a credit
/// balance, and so does the total ([`JobReward::total_cr`]).
///
/// # Panics
///
/// When `advancement` lies outside `[0, 1]`, or when `kind` names an item
/// the catalog lacks or a craft-only one: a board draws its items from the
/// catalog's traded items and a civilization's advancement is clamped, so
/// each is an assembly fault.
pub fn job_reward(
    kind: &JobType,
    leg_m: u32,
    threat: u32,
    advancement: f32,
    fee_cr: u32,
    items: &GameItems,
) -> JobReward {
    assert!(
        (0.0..=1.0).contains(&advancement),
        "job_reward: the advancement {advancement} lies outside [0, 1]"
    );
    let factor = 1.0 + 2.0 * f64::from(advancement);
    // A float past u32 saturates on the cast; the terms are never negative.
    let scaled = |cr: f64| (cr * factor).round() as u32;
    let saturated = |cr: u64| u32::try_from(cr).unwrap_or(u32::MAX);
    let at_ask = |item: &ItemDesignId, count: u32| items.design(item).traded_price().buy_cr(count);
    let (base_cr, goods_cr) = match kind {
        JobType::Procure { item, count } => (0, at_ask(item, *count).saturating_mul(3) / 2),
        JobType::Recover { item, count, .. } => (
            RECOVER_BASE_CR,
            (at_ask(item, *count) / 2).min(u64::from(RECOVER_GOODS_CAP_CR)),
        ),
        JobType::Escort { cargo_cr, .. } => (ESCORT_BASE_CR, u64::from(cargo_cr / 4)),
        JobType::Distress { .. } => (DISTRESS_BASE_CR, 0),
        JobType::Supply { item, count, .. } => {
            (SUPPLY_BASE_CR, at_ask(item, *count).saturating_mul(3) / 2)
        }
        JobType::Neutralize { .. } => (NEUTRALIZE_BASE_CR, 0),
    };
    JobReward {
        base_cr: scaled(f64::from(base_cr)).saturating_add(fee_cr),
        goods_cr: saturated(goods_cr),
        range_cr: scaled(f64::from(JOB_RANGE_CR_PER_KM) * f64::from(leg_m) / 1_000.0),
        threat_cr: JOB_THREAT_CR_PER_WEAPON.saturating_mul(threat),
    }
}

impl Job {
    /// The body that posted the job: a station, or the hull that hailed.
    pub fn posted_by(&self) -> &GeneratedBodyId {
        &self.id.poster
    }

    /// The one line a board or a list calls the job by: `Bring 4 Iron ore`,
    /// `Recover 3 Frame from Vell derelict`, `Escort a hauler carrying
    /// 1200 cr`, `Answer a distress call`, `Neutralize Harrow armored`,
    /// `Rescue a stranded crew with 3 Medkit` ([`SupplyFramingType::title`]).
    /// An item the catalog lacks reads by its id, and a supply job for one
    /// as a plain run; the save check refuses one before a Load.
    pub fn title(&self, items: &GameItems) -> String {
        let item_name = |item: &ItemDesignId| {
            items
                .get(item)
                .map_or_else(|| item.to_string(), |design| design.name.clone())
        };
        match &self.kind {
            JobType::Procure { item, count } => format!("Bring {count} {}", item_name(item)),
            JobType::Recover {
                wreck_name,
                item,
                count,
                ..
            } => format!("Recover {count} {} from {wreck_name}", item_name(item)),
            JobType::Escort { cargo_cr, .. } => {
                format!("Escort a hauler carrying {}", cr_text(*cargo_cr))
            }
            JobType::Distress { .. } => "Answer a distress call".to_string(),
            JobType::Neutralize { hull_name, .. } => format!("Neutralize {hull_name}"),
            JobType::Supply { item, count, .. } => {
                supply_framing(item, items).title(*count, &item_name(item))
            }
        }
    }

    /// The verb the objective chip on the job's target reads while the job
    /// is undone: the kind's [`JobType::label`], or a supply job's framing
    /// verb ([`SupplyFramingType::verb`]).
    pub fn verb(&self, items: &GameItems) -> &'static str {
        match &self.kind {
            JobType::Supply { item, .. } => supply_framing(item, items).verb(),
            JobType::Procure { .. }
            | JobType::Recover { .. }
            | JobType::Escort { .. }
            | JobType::Distress { .. }
            | JobType::Neutralize { .. } => self.kind.label(),
        }
    }

    /// What the player has to do before the hand-in, as one sentence, for the
    /// Jobs inspector and the chart's job note. The hand-in and its rules are
    /// not repeated here: the inspector's rows say where. An item the catalog
    /// lacks reads by its id, as in [`Job::title`].
    pub fn task(&self, items: &GameItems) -> String {
        let item_name = |item: &ItemDesignId| {
            items
                .get(item)
                .map_or_else(|| item.to_string(), |design| design.name.clone())
        };
        match &self.kind {
            JobType::Procure { item, count } => {
                format!("Bring {count} {} in your cargo.", item_name(item))
            }
            JobType::Recover {
                wreck_name,
                item,
                count,
                ..
            } => format!(
                "Dock with {wreck_name}, take all {count} {} from it, and undock with them \
                 aboard.",
                item_name(item)
            ),
            JobType::Escort { .. } => {
                "Stay within 1 km of the hauler until it arrives.".to_string()
            }
            JobType::Distress { .. } => "Dock with the stranded caller.".to_string(),
            JobType::Neutralize { hull_name, .. } => {
                format!("Find {hull_name} and neutralize or destroy it.")
            }
            JobType::Supply { item, count, .. } => {
                supply_framing(item, items).task(*count, &item_name(item))
            }
        }
    }

    /// Every item id the job names.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        match &self.kind {
            JobType::Procure { item, .. }
            | JobType::Recover { item, .. }
            | JobType::Supply { item, .. } => Some(item),
            JobType::Escort { .. } | JobType::Distress { .. } | JobType::Neutralize { .. } => None,
        }
        .into_iter()
    }

    /// The generated body the job is about in the world, or none for a
    /// procurement: the wreck, the hauler, the caller or the hull.
    pub fn located_body(&self) -> Option<&GeneratedBodyId> {
        match &self.kind {
            JobType::Procure { .. } => None,
            JobType::Recover { wreck, .. } => Some(wreck),
            JobType::Escort { hauler, .. } => Some(hauler),
            JobType::Distress { caller } | JobType::Supply { caller, .. } => Some(caller),
            JobType::Neutralize { hull, .. } => Some(hull),
        }
    }

    /// The raiders an escort meets, in index order; empty for every other
    /// kind.
    pub fn raider_ids(&self) -> Vec<GeneratedBodyId> {
        match &self.kind {
            JobType::Escort { raiders, .. } => (0..*raiders)
                .map(|index| self.id.spawned_body("raider", index))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Whether the wreck of a recovery or the hull of a neutralize is the
    /// job's own: the board found none in the field, so the accept puts it
    /// in the world under an id the job mints. `false` for a target that
    /// stood in the field at posting and for every other kind.
    pub fn spawns_target(&self) -> bool {
        if self.id.slot_posting().is_none() {
            return false;
        }
        match &self.kind {
            JobType::Recover { wreck, .. } => *wreck == self.id.spawned_body("wreck", 0),
            JobType::Neutralize { hull, .. } => *hull == self.id.spawned_body("raider", 0),
            JobType::Procure { .. }
            | JobType::Escort { .. }
            | JobType::Distress { .. }
            | JobType::Supply { .. } => false,
        }
    }

    /// Every body the accept puts in the world: the hauler and its raiders,
    /// the caller of a distress call or a supply job, or the own wreck of a
    /// recovery or the own raider of a neutralize ([`Job::spawns_target`]).
    /// Empty for a procurement, for a recovery and a neutralize that name a
    /// body of the field, which stands already, and for a hail job, whose
    /// caller hailed before the accept and stays in the world when the job
    /// ends.
    pub fn spawned_bodies(&self) -> Vec<GeneratedBodyId> {
        if self.id.is_hail() {
            return Vec::new();
        }
        match &self.kind {
            JobType::Escort { hauler, .. } => std::iter::once(hauler.clone())
                .chain(self.raider_ids())
                .collect(),
            JobType::Distress { caller } | JobType::Supply { caller, .. } => vec![caller.clone()],
            JobType::Recover { wreck: target, .. } | JobType::Neutralize { hull: target, .. } => {
                if self.spawns_target() {
                    vec![target.clone()]
                } else {
                    Vec::new()
                }
            }
            JobType::Procure { .. } => Vec::new(),
        }
    }

    /// Refuse a job no board and no hail could have posted: a zero count,
    /// cargo or reward, a slot past the board, a visit or scenario job that
    /// is no procurement, a scenario key [`is_job_post_key`] refuses, a hail
    /// job that is neither a distress call nor a supply job, a hand-in
    /// elsewhere than the poster, a spawned body not named by the job, or a
    /// hail job whose caller is not its poster.
    pub fn validate(&self) -> Result<(), String> {
        match &self.id.source {
            JobSourceType::Slot { slot, .. } if *slot >= JOBS_PER_BOARD => {
                return Err(format!(
                    "the job '{}' holds slot {slot}, past the {JOBS_PER_BOARD} a board posts",
                    self.id
                ));
            }
            JobSourceType::Visit { .. } if !self.kind.is_procurement() => {
                return Err(format!(
                    "the visit job '{}' is a {}, not a procurement",
                    self.id,
                    self.kind.label()
                ));
            }
            JobSourceType::Scenario { .. } if !self.kind.is_procurement() => {
                return Err(format!(
                    "the scenario job '{}' is a {}, not a procurement",
                    self.id,
                    self.kind.label()
                ));
            }
            JobSourceType::Scenario { key } if !is_job_post_key(key) => {
                return Err(format!(
                    "the scenario job '{}' is posted under the key '{key}', which is not a \
                     lowercase letter followed by lowercase letters, digits and '_'",
                    self.id
                ));
            }
            JobSourceType::Hail { .. }
                if !matches!(self.kind, JobType::Distress { .. } | JobType::Supply { .. }) =>
            {
                return Err(format!(
                    "the hail job '{}' is a {}, not a distress call or a supply job",
                    self.id,
                    self.kind.label()
                ));
            }
            JobSourceType::Slot { .. }
            | JobSourceType::Visit { .. }
            | JobSourceType::Scenario { .. }
            | JobSourceType::Hail { .. } => {}
        }
        if self.reward.total_cr() == 0 {
            return Err(format!("the job '{}' pays nothing", self.id));
        }
        if self.target != self.id.poster {
            return Err(format!(
                "the job '{}' hands in at '{}', not at its poster",
                self.id, self.target
            ));
        }
        // A board job puts its caller in the world under an id of its own;
        // a hail job's caller is the hull that hailed.
        let own_caller = || {
            if self.id.is_hail() {
                self.id.poster.clone()
            } else {
                self.id.spawned_body("caller", 0)
            }
        };
        match &self.kind {
            JobType::Procure { item, count } | JobType::Recover { item, count, .. } => {
                if *count == 0 {
                    return Err(format!("the job '{}' asks for 0 of '{item}'", self.id));
                }
            }
            JobType::Escort {
                hauler,
                cargo_cr,
                raiders,
            } => {
                if *cargo_cr == 0 {
                    return Err(format!("the escort '{}' carries nothing", self.id));
                }
                if !(1..=ESCORT_RAIDERS_MAX).contains(raiders) {
                    return Err(format!(
                        "the escort '{}' meets {raiders} raider(s), not 1 to \
                         {ESCORT_RAIDERS_MAX}",
                        self.id
                    ));
                }
                if *hauler != self.id.spawned_body("hauler", 0) {
                    return Err(format!(
                        "the escort '{}' names the hauler '{hauler}', not its own",
                        self.id
                    ));
                }
            }
            JobType::Distress { caller } => {
                if *caller != own_caller() {
                    return Err(format!(
                        "the distress call '{}' names the caller '{caller}', not its own",
                        self.id
                    ));
                }
            }
            JobType::Supply {
                caller,
                item,
                count,
            } => {
                if *count == 0 {
                    return Err(format!(
                        "the supply job '{}' asks for 0 of '{item}'",
                        self.id
                    ));
                }
                if *caller != own_caller() {
                    return Err(format!(
                        "the supply job '{}' names the caller '{caller}', not its own",
                        self.id
                    ));
                }
            }
            JobType::Neutralize { .. } => {}
        }
        Ok(())
    }
}

/// The framing of a supply job for `item`: a plain run for an item the
/// catalog lacks, which the save check refuses before a Load.
fn supply_framing(item: &ItemDesignId, items: &GameItems) -> SupplyFramingType {
    items
        .get(item)
        .map_or(SupplyFramingType::SupplyRun, SupplyFramingType::of)
}

/// The one line a job is called by: its title from the catalog, or by its
/// kind and its item id while no catalog is loaded.
pub fn job_title(job: &Job, items: Option<&GameItems>) -> String {
    items.map_or_else(
        || match &job.kind {
            JobType::Procure { item, count } => format!("Bring {count} {item}"),
            JobType::Recover {
                wreck_name,
                item,
                count,
                ..
            } => format!("Recover {count} {item} from {wreck_name}"),
            JobType::Escort { .. }
            | JobType::Distress { .. }
            | JobType::Neutralize { .. }
            | JobType::Supply { .. } => job.title(&GameItems::default()),
        },
        |items| job.title(items),
    )
}

/// How many raiders lie in wait for an escort posted by a civilization of
/// `advancement`: one draw off `rng` inside its [`ESCORT_RAIDER_BANDS`] row.
///
/// # Panics
///
/// When `advancement` lies outside `[0, 1]`: a civilization's advancement
/// is clamped there, so another value is an assembly fault.
fn draw_escort_raiders(advancement: f32, rng: &mut WyRand) -> u32 {
    let (_, least, most, _) = escort_raider_band(advancement, "draw_escort_raiders");
    rng.random_range(least..=most)
}

/// The least and the most raiders an escort posted by a civilization of
/// `advancement` draws, both included: its [`ESCORT_RAIDER_BANDS`] row.
///
/// # Panics
///
/// When `advancement` lies outside `[0, 1]`: a civilization's advancement
/// is clamped there, so another value is an assembly fault.
pub fn escort_raider_counts(advancement: f32) -> (u32, u32) {
    let (_, least, most, _) = escort_raider_band(advancement, "escort_raider_counts");
    (least, most)
}

/// How large each raider of an escort posted by a civilization of
/// `advancement` may grow: its [`ESCORT_RAIDER_BANDS`] row.
///
/// # Panics
///
/// When `advancement` lies outside `[0, 1]`: a civilization's advancement
/// is clamped there, so another value is an assembly fault.
pub fn escort_raider_size(advancement: f32) -> ShipSizeType {
    escort_raider_band(advancement, "escort_raider_size").3
}

/// The weapons each raider of an escort posted by a civilization of
/// `advancement` carries: the weapon slots of a scavenger of its band's
/// size ([`ShipSizeType::weapon_slots`]). A budget raider mounts one turret
/// per slot; a slot of the last band's raider may mount a mirrored pair,
/// which counts once.
///
/// # Panics
///
/// When `advancement` lies outside `[0, 1]`: a civilization's advancement
/// is clamped there, so another value is an assembly fault.
pub fn escort_raider_weapons(advancement: f32) -> u32 {
    escort_raider_band(advancement, "escort_raider_weapons")
        .3
        .weapon_slots(ShipRoleType::Scavenger, advancement)
}

/// The [`ESCORT_RAIDER_BANDS`] row `advancement` falls in, for `caller`'s
/// panic.
fn escort_raider_band(advancement: f32, caller: &str) -> (f32, u32, u32, ShipSizeType) {
    assert!(
        (0.0..=1.0).contains(&advancement),
        "{caller}: the advancement {advancement} lies outside [0, 1]"
    );
    *ESCORT_RAIDER_BANDS
        .iter()
        .rev()
        .find(|(from, ..)| advancement >= *from)
        .expect("the first band starts at 0")
}

/// The board a living generated station posts, on its root: its slots'
/// offers ([`JobPostings`]), in slot order. Put there by the open world the
/// frame the station stands under its cell's root with the cells around it
/// live, and put back from the same offers after a thaw or a Load. The pane
/// hides the jobs the player holds or completed.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct JobBoard(pub Vec<Job>);

impl JobBoard {
    /// The posted job `id`, if this board posted it.
    pub fn job(&self, id: &JobId) -> Option<&Job> {
        self.0.iter().find(|job| job.id == *id)
    }
}

/// The board of the station the player started docked at: the one board
/// whose every slot posts a job the hull it posts for can do
/// ([`station_job_offers`]), so the first jobs are ones the start can
/// finish. Put beside the [`JobBoard`] by the open world from the session's
/// starting station id, for as long as the session lasts, and never on
/// another board.
#[derive(Component, Debug, Default)]
pub struct StarterBoardMarker;

/// Raised by the Jobs pane once a job is held, so the open world puts
/// the job's bodies ([`Job::spawned_bodies`]) in the world.
#[derive(Event, Clone, Debug)]
pub struct JobAccepted {
    /// The job just held.
    pub job: Job,
}

/// Raised by the open world the moment a held job's work is done: where it
/// marks an event job done ([`Jobs::mark_done`]), and on the frame a
/// procurement or a recovery turns ready ([`Jobs::is_ready`]), again each
/// time it turns ready after its stack left. Only the open world raises it:
/// a Load restores done and ready jobs without it, a fixture marks in
/// place, a hand-in and a drop are not a done.
#[derive(Event, Clone, Debug)]
pub struct JobDone {
    /// The held job just marked done.
    pub job: Job,
}

/// Raised by the Jobs pane once a hand-in is paid and the job is listed
/// completed ([`Jobs::complete`]). Only the pane raises it: a Load restores
/// completed jobs without it.
#[derive(Event, Clone, Debug)]
pub struct JobHandedIn {
    /// The job just completed.
    pub job: Job,
    /// The code the job was held under ([`Jobs::mark_code`]), read before
    /// the hand-in took it off the held list.
    pub code: String,
    /// The hull the reward was paid to: the hull the player controlled at
    /// the hand-in. A later Switch does not change it.
    pub hull: Entity,
}

/// Raised where a held job is dropped ([`Jobs::drop`]): by the open world
/// for a job it lost, by the Jobs pane for one the player abandoned. A Load
/// restores dropped ids without it.
#[derive(Event, Clone, Debug)]
pub struct JobDropped {
    /// The job just dropped.
    pub job: Job,
    /// Who dropped it.
    pub cause: JobDropCauseType,
}

/// Why a dock with a held supply job's caller delivers nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SupplyRefusalType {
    /// The hold carries fewer units than the job asks: all or nothing, so
    /// the dock takes none.
    ShortItems {
        /// The item asked for.
        item: ItemDesignId,
        /// Units asked for.
        need: u32,
        /// Units in the hold.
        have: u32,
    },
}

/// Plan the delivery a dock with a supply job's caller makes from `hold`:
/// it takes all `count` of `item`, which the caller of the plan removes and
/// destroys, as a procurement's hand-in does. Refused, the hold is
/// untouched and the job stays open, so a later dock with the whole stack
/// aboard delivers it.
pub fn plan_job_supply(
    hold: &ShipInventory,
    item: &ItemDesignId,
    count: u32,
) -> Result<(), SupplyRefusalType> {
    let have = hold.count(item);
    if have < count {
        return Err(SupplyRefusalType::ShortItems {
            item: item.clone(),
            need: count,
            have,
        });
    }
    Ok(())
}

/// Raised by the open world when the player's dock with a held supply job's
/// caller delivers nothing ([`plan_job_supply`]): the job stays held and
/// not done. Once per refused dock.
#[derive(Event, Clone, Debug)]
pub struct SupplyRefused {
    /// The held supply job the dock did not deliver.
    pub id: JobId,
    /// Why.
    pub refusal: SupplyRefusalType,
}

/// An undone escort's leg: the mark its hauler flies to and whether the
/// hauler left. The hauler waits off its poster until the player stands
/// undocked from the poster and within 1 km of the hauler, then flies to the
/// mark; a thaw or a Load keeps the hauler's order, and the open world
/// crate orders a hauler that carries none from this record.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct EscortLeg {
    /// Where the hauler's leg ends.
    pub mark: Meters3,
    /// Whether the hauler left for its mark.
    pub started: bool,
}

/// The player's jobs: the jobs held, in accept order, the ids of the held
/// event jobs whose work is done ([`Jobs::mark_done`]), the jobs completed,
/// in hand-in order, the leg of each held escort not yet done, the units
/// each held recovery took off its wreck ([`Jobs::count_wreck_transfer`])
/// and the id of every job dropped, whose posting is retired. A completed
/// job keeps its kind, its poster and its names: the role goal counts the
/// hand-ins by kind and by the poster's cell.
///
/// Cleared with the chart whenever the world on hand goes: an unload, a
/// Retry, a replaced scenario. A Load restores the saved record on the
/// frame the world arms.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Jobs {
    held: Vec<Job>,
    done: Vec<JobId>,
    completed: Vec<Job>,
    legs: BTreeMap<JobId, EscortLeg>,
    /// The net units of each held recovery's item moved off its wreck into
    /// the player's hold since the accept: a Take adds, a Give back takes
    /// off. A recovery that took none has no entry.
    taken: BTreeMap<JobId, u32>,
    dropped: BTreeSet<JobId>,
    /// Job bodies the player refurbished and owns. A held job keeps its
    /// objective and payment on such a body, but no chip or map mark
    /// presents the owned hull as a job object ([`Jobs::marked_body`]).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "BTreeSet::is_empty")
    )]
    claimed: BTreeSet<GeneratedBodyId>,
}

impl Jobs {
    /// Whether the player holds no job, completed none and dropped none.
    pub fn is_empty(&self) -> bool {
        self.held.is_empty() && self.completed.is_empty() && self.dropped.is_empty()
    }

    /// Forget everything.
    pub fn clear(&mut self) {
        self.held.clear();
        self.done.clear();
        self.completed.clear();
        self.legs.clear();
        self.taken.clear();
        self.dropped.clear();
        self.claimed.clear();
    }

    /// Record that the player now owns the job body `body`. Its jobs keep
    /// their objectives; only the job marks leave the hull.
    pub fn claim_body(&mut self, body: GeneratedBodyId) {
        self.claimed.insert(body);
    }

    /// Whether the player owns the job body `body` ([`Jobs::claim_body`]).
    pub fn is_claimed(&self, body: &GeneratedBodyId) -> bool {
        self.claimed.contains(body)
    }

    /// The jobs held, in accept order.
    pub fn held(&self) -> &[Job] {
        &self.held
    }

    /// The held jobs whose work is done, in the order it was done.
    pub fn done(&self) -> &[JobId] {
        &self.done
    }

    /// The jobs completed, in hand-in order.
    pub fn completed(&self) -> &[Job] {
        &self.completed
    }

    /// The held job `id`, if the player holds it.
    pub fn job(&self, id: &JobId) -> Option<&Job> {
        self.held.iter().find(|job| job.id == *id)
    }

    /// The code the chart and the world marker call the held job `id` by:
    /// `JOB-n`, its 1-based place in the accept order. None when the player
    /// does not hold it.
    pub fn mark_code(&self, id: &JobId) -> Option<String> {
        self.held
            .iter()
            .position(|job| job.id == *id)
            .map(|index| format!("JOB-{}", index + 1))
    }

    /// The standing body the held job `job` sends the player to: its poster
    /// once ready ([`Jobs::is_ready`] against `hold`), else the body its work
    /// is about; none for a procurement not ready or for a body the player
    /// claimed ([`Jobs::claim_body`]). Both are the caller for a hail job.
    pub fn marked_body<'a>(
        &self,
        job: &'a Job,
        hold: Option<&ShipInventory>,
    ) -> Option<&'a GeneratedBodyId> {
        if self.is_ready(job, hold) {
            Some(job.posted_by())
        } else {
            job.located_body().filter(|body| !self.is_claimed(body))
        }
    }

    /// Whether the player holds the job `id`.
    pub fn holds(&self, id: &JobId) -> bool {
        self.job(id).is_some()
    }

    /// Whether the held event job `id` was marked done ([`Jobs::mark_done`])
    /// and waits for its hand-in. A procurement and a recovery are never
    /// marked: what the player reads as done for any job is
    /// [`Jobs::is_ready`].
    pub fn is_done(&self, id: &JobId) -> bool {
        self.done.contains(id)
    }

    /// Whether only the hand-in is left for the held job `job`: a
    /// procurement or a recovery while its progress against `hold` is full
    /// ([`Jobs::progress`]), any other job once marked done
    /// ([`Jobs::is_done`]). Every surface that reads a job `Done` asks this.
    /// An offer is never ready, whatever the hold carries.
    pub fn is_ready(&self, job: &Job, hold: Option<&ShipInventory>) -> bool {
        if !self.holds(&job.id) {
            return false;
        }
        match &job.kind {
            JobType::Procure { .. } | JobType::Recover { .. } => {
                let (have, need) = self.progress(job, hold);
                have >= need
            }
            JobType::Escort { .. }
            | JobType::Distress { .. }
            | JobType::Neutralize { .. }
            | JobType::Supply { .. } => self.is_done(&job.id),
        }
    }

    /// Whether the player completed the job `id`.
    pub fn is_completed(&self, id: &JobId) -> bool {
        self.completed.iter().any(|job| job.id == *id)
    }

    /// Whether the player dropped the job `id`: it is over without a hand-in
    /// and its posting is retired, never offered or accepted again.
    pub fn is_dropped(&self, id: &JobId) -> bool {
        self.dropped.contains(id)
    }

    /// Hold `job`.
    ///
    /// # Panics
    ///
    /// When the job is already held, completed or dropped: the caller plans
    /// an accept first ([`plan_job_accept`]).
    pub fn accept(&mut self, job: Job) {
        assert!(
            !self.holds(&job.id) && !self.is_completed(&job.id),
            "Jobs accepts '{}' twice",
            job.id
        );
        assert!(
            !self.is_dropped(&job.id),
            "Jobs accepts '{}', which was dropped",
            job.id
        );
        self.held.push(job);
    }

    /// Record that the held event job `id`'s work is done. An escort's leg
    /// is over.
    ///
    /// # Panics
    ///
    /// When the job is not held, is done already, or is a procurement or a
    /// recovery, whose readiness is its hold ([`Jobs::is_ready`]): the world
    /// crate marks an event job once, on the event that does it.
    pub fn mark_done(&mut self, id: &JobId) {
        let job = self
            .job(id)
            .unwrap_or_else(|| panic!("Jobs marks '{id}' done, which is not held"));
        assert!(
            !matches!(job.kind, JobType::Procure { .. } | JobType::Recover { .. }),
            "Jobs marks the item job '{id}' done: its hold makes it ready"
        );
        assert!(!self.is_done(id), "Jobs marks '{id}' done twice");
        self.done.push(id.clone());
        self.legs.remove(id);
    }

    /// Lay the leg of the held escort `id` to `mark`, not started.
    ///
    /// # Panics
    ///
    /// When `id` is not a held escort, is done, or has a leg: the world
    /// crate lays a leg once, when the accept puts the hauler in the world.
    pub fn lay_leg(&mut self, id: &JobId, mark: Meters3) {
        assert!(
            self.job(id)
                .is_some_and(|job| matches!(job.kind, JobType::Escort { .. })),
            "Jobs lays a leg for '{id}', which is not a held escort"
        );
        assert!(
            !self.is_done(id),
            "Jobs lays a leg for '{id}', which is done"
        );
        let laid = self.legs.insert(
            id.clone(),
            EscortLeg {
                mark,
                started: false,
            },
        );
        assert!(laid.is_none(), "Jobs lays the leg of '{id}' twice");
    }

    /// Record that the hauler of the held escort `id` left for its mark.
    ///
    /// # Panics
    ///
    /// When `id` has no leg or its leg started already.
    pub fn start_leg(&mut self, id: &JobId) {
        let leg = self
            .legs
            .get_mut(id)
            .unwrap_or_else(|| panic!("Jobs starts the leg of '{id}', which has none"));
        assert!(!leg.started, "Jobs starts the leg of '{id}' twice");
        leg.started = true;
    }

    /// The leg of every held escort not yet done, in id order.
    pub fn legs(&self) -> impl Iterator<Item = (&JobId, &EscortLeg)> + '_ {
        self.legs.iter()
    }

    /// Count `units` of the held recovery `id`'s item moved between its
    /// wreck and the player's hold: a Take adds them, a Give back to the
    /// wreck takes them off, down to none. The open world calls it for each
    /// transfer the Inventory pane moves while docked with the wreck.
    ///
    /// # Panics
    ///
    /// When `id` is not a held recovery: the caller matches the transfer's
    /// partner and item against the held jobs first.
    pub fn count_wreck_transfer(&mut self, id: &JobId, transfer: ItemTransferType, units: u32) {
        assert!(
            self.job(id)
                .is_some_and(|job| matches!(job.kind, JobType::Recover { .. })),
            "Jobs counts a wreck transfer for '{id}', which is not a held recovery"
        );
        let taken = self.taken.get(id).copied().unwrap_or(0);
        let taken = match transfer {
            ItemTransferType::Take => taken.saturating_add(units),
            ItemTransferType::Give => taken.saturating_sub(units),
        };
        if taken == 0 {
            self.taken.remove(id);
        } else {
            self.taken.insert(id.clone(), taken);
        }
    }

    /// The net units the held recovery `id` took off its wreck
    /// ([`Jobs::count_wreck_transfer`]); zero for any other id.
    pub fn taken(&self, id: &JobId) -> u32 {
        self.taken.get(id).copied().unwrap_or(0)
    }

    /// The units of a recovery `job` the player has: those it took off its
    /// wreck ([`Jobs::taken`]) that `hold` still carries, at most the
    /// stack. Zero for an offer and for every other kind.
    pub fn recovered(&self, job: &Job, hold: Option<&ShipInventory>) -> u32 {
        let JobType::Recover { item, count, .. } = &job.kind else {
            return 0;
        };
        let held = hold.map_or(0, |hold| hold.count(item));
        self.taken(&job.id).min(held).min(*count)
    }

    /// The progress of `job`, held or offered, as `have / need`: the units
    /// in `hold` against the stack for a procurement and an undone supply
    /// job, the units [`Jobs::recovered`] counts for a recovery, done or
    /// not ([`Jobs::is_done`]) for the rest. A held procurement or recovery
    /// at full progress is ready ([`Jobs::is_ready`]). A done supply job reads full:
    /// its dock took the stack. An offer is not done and took nothing.
    pub fn progress(&self, job: &Job, hold: Option<&ShipInventory>) -> (u32, u32) {
        let done = self.is_done(&job.id);
        match &job.kind {
            JobType::Procure { item, count } | JobType::Supply { item, count, .. } => {
                let have = hold.map_or(0, |hold| hold.count(item)).min(*count);
                (if done { *count } else { have }, *count)
            }
            JobType::Recover { count, .. } => (self.recovered(job, hold), *count),
            JobType::Escort { .. } | JobType::Distress { .. } | JobType::Neutralize { .. } => {
                (u32::from(done), 1)
            }
        }
    }

    /// Move the held job `id` to the completed list and give it back.
    ///
    /// # Panics
    ///
    /// When the job is not held: the caller plans a hand-in first
    /// ([`plan_job_hand_in`]).
    pub fn complete(&mut self, id: &JobId) -> Job {
        let job = self.take(id);
        self.completed.push(job.clone());
        job
    }

    /// Take the held job `id` off the list, done or not, and give it back:
    /// the job is over without a hand-in, as when its hauler is lost. Its id
    /// is recorded ([`Jobs::is_dropped`]): the posting is retired, so the
    /// open world crate renews its slot and never puts its bodies, or
    /// their wrecks, in the world under the same ids again.
    ///
    /// # Panics
    ///
    /// When the job is not held.
    pub fn drop(&mut self, id: &JobId) -> Job {
        let job = self.take(id);
        self.dropped.insert(id.clone());
        job
    }

    /// Take the held job `id` off the list with its done mark, its leg and
    /// its taken count.
    ///
    /// # Panics
    ///
    /// When the job is not held.
    fn take(&mut self, id: &JobId) -> Job {
        let at = self
            .held
            .iter()
            .position(|job| job.id == *id)
            .unwrap_or_else(|| panic!("Jobs takes '{id}', which is not held"));
        self.done.retain(|done| done != id);
        self.legs.remove(id);
        self.taken.remove(id);
        self.held.remove(at)
    }

    /// Every item id a held job names.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> + '_ {
        self.held.iter().flat_map(Job::item_ids)
    }

    /// Refuse a record a Load could not have built: a job held or completed
    /// twice, held and completed at once, held or completed and dropped at
    /// once, done but not held, a leg no held, undone escort has, a held,
    /// undone escort with no leg, a taken count of zero or for a job that is
    /// no held recovery, or a job [`Job::validate`] refuses.
    pub fn validate(&self) -> Result<(), String> {
        for (index, job) in self.held.iter().enumerate() {
            job.validate()?;
            if self.held[..index].iter().any(|other| other.id == job.id) {
                return Err(format!("the jobs hold '{}' twice", job.id));
            }
            if self.is_completed(&job.id) {
                return Err(format!("the jobs hold '{}' and list it completed", job.id));
            }
            if self.is_dropped(&job.id) {
                return Err(format!("the jobs hold '{}' and list it dropped", job.id));
            }
            let escort = matches!(job.kind, JobType::Escort { .. });
            if escort && !self.is_done(&job.id) && !self.legs.contains_key(&job.id) {
                return Err(format!("the jobs hold the escort '{}' with no leg", job.id));
            }
        }
        for id in self.legs.keys() {
            let escort = self
                .job(id)
                .is_some_and(|job| matches!(job.kind, JobType::Escort { .. }));
            if !escort || self.is_done(id) {
                return Err(format!(
                    "the jobs lay a leg for '{id}', which is no held, undone escort"
                ));
            }
        }
        for (id, taken) in &self.taken {
            let recovery = self
                .job(id)
                .is_some_and(|job| matches!(job.kind, JobType::Recover { .. }));
            if !recovery {
                return Err(format!(
                    "the jobs count units taken for '{id}', which is no held recovery"
                ));
            }
            if *taken == 0 {
                return Err(format!("the jobs count 0 units taken for '{id}'"));
            }
        }
        for (index, id) in self.done.iter().enumerate() {
            if !self.holds(id) {
                return Err(format!("the jobs list '{id}' done but not held"));
            }
            if self.done[..index].contains(id) {
                return Err(format!("the jobs list '{id}' done twice"));
            }
        }
        for (index, job) in self.completed.iter().enumerate() {
            job.validate()?;
            if self.completed[..index]
                .iter()
                .any(|other| other.id == job.id)
            {
                return Err(format!("the jobs list '{}' completed twice", job.id));
            }
            if self.is_dropped(&job.id) {
                return Err(format!("the jobs list '{}' completed and dropped", job.id));
            }
        }
        Ok(())
    }
}

/// A derelict standing near a station when its board posts, with what its
/// hold carries: a Recover candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobWreck {
    /// The wreck's generated id.
    pub id: GeneratedBodyId,
    /// What it is called.
    pub name: String,
    /// Its hold's stacks, each above zero.
    pub stacks: Vec<(ItemDesignId, u32)>,
    /// How far it stands from the poster, in meters: the leg of a recovery
    /// that names it.
    pub leg_m: u32,
}

/// A hostile intact hull standing near a station when its board posts: a
/// Neutralize candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobHull {
    /// The hull's generated id.
    pub id: GeneratedBodyId,
    /// What it is called.
    pub name: String,
    /// How far it stands from the poster, in meters: the leg of a
    /// neutralize that names it.
    pub leg_m: u32,
    /// Its live weapon sections: turrets, torpedo bays and railguns. The
    /// threat of a neutralize that names it; an unarmed hull counts zero.
    pub weapons: u32,
}

/// What stands around a station when its board posts: the located bodies
/// its jobs may name. The poster lists them in id order, so the board does
/// not depend on query order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobField {
    /// The derelicts with something in their hold.
    pub wrecks: Vec<JobWreck>,
    /// The hostile hulls still standing and not neutralized.
    pub hostiles: Vec<JobHull>,
}

/// The item categories a station in a cell with `clusters` asks for. A cell
/// with no cluster body asks for every category but ammunition and
/// contraband. No cell asks for contraband: a board is drawn without its
/// station's law, and a lawful station's market does not deal in it.
fn wanted_categories(clusters: &[ClusterType]) -> Vec<ItemCategoryType> {
    let mut wanted = Vec::new();
    let mut want = |category: ItemCategoryType| {
        if !wanted.contains(&category) {
            wanted.push(category);
        }
    };
    if clusters.is_empty() {
        for category in [
            ItemCategoryType::Raw,
            ItemCategoryType::Food,
            ItemCategoryType::Parts,
            ItemCategoryType::Repair,
        ] {
            want(category);
        }
    }
    for cluster in clusters {
        match cluster {
            ClusterType::AsteroidRich | ClusterType::RockOnly => want(ItemCategoryType::Raw),
            ClusterType::PlanetHeavy => {
                want(ItemCategoryType::Food);
                want(ItemCategoryType::Raw);
            }
            ClusterType::DerelictField => {
                want(ItemCategoryType::Parts);
                want(ItemCategoryType::Repair);
            }
        }
    }
    wanted
}

/// What a station's own jobs put in the world on the accept: the target of
/// a recovery or a neutralize that finds no body in the [`JobField`]. The
/// open world crate fills it from the poster's civilization, whose hulls
/// the jobs spawn.
pub struct JobSpawns<'a> {
    /// What a recovery's own wreck is called.
    pub wreck_name: String,
    /// The hold of the wreck the slot job of an id would put in the world:
    /// its stacks, at least one, each above zero. The same id gives the
    /// same hold, the one the accept spawns the wreck with. Asked only for
    /// a slot that posts a recovery with no wreck of the field left.
    pub wreck_hold: &'a dyn Fn(&JobId) -> Vec<(ItemDesignId, u32)>,
    /// What a neutralize's own raider is called.
    pub raider_name: String,
    /// Whether the accept can lay this job's leg in the world. Asked only
    /// for a job that puts bodies in the world ([`Job::spawned_bodies`]).
    /// The open world answers false when every draw of the leg would put a
    /// body outside a bounded world's extent.
    pub leg_fits: &'a dyn Fn(&Job) -> bool,
}

/// The offers the slots `ids` of one station's board post in the world of
/// `seed`, the station standing in a cell whose clusters are `clusters`,
/// for a start whose boards lean by `mix`, with `field` standing around it
/// and `spawns` for the targets it lacks, beside the board's `standing`
/// offers, which keep their slots: one offer per id, in order, each kind
/// drawn by the mix's weights. No offer names a body a standing offer
/// names, and a procurement asks for no item a standing one asks for while
/// the pool allows. The caller leaves out of `field` every body another
/// board or a held job names ([`JobPostings::named_bodies`]).
///
/// A procurement asks for an item from the categories the cell asks for
/// ([`wanted_categories`]), distinct while the pool allows, a draw of
/// [`PROCURE_COUNT`] units, or lots of [`RAW_PROCURE_LOT`] for raw
/// material. A recovery names a wreck of the field and one of its stacks,
/// whole; with no wreck left it names its own, a wreck the accept puts a
/// drawn leg out ([`JOB_LEG_M`]) with the hold `spawns` gives. An escort
/// names a hauler carrying [`ESCORT_CARGO_CR`] at ask past the raiders its
/// poster's advancement draws. A neutralize names a hostile of the field;
/// with none left it names its own, one raider of the escort band of the
/// poster's advancement ([`escort_raider_size`]) that the accept puts a
/// drawn leg out ([`NEUTRALIZE_LEG_M`]), its weapons
/// ([`escort_raider_weapons`]) the job's threat. A supply job draws a
/// framing, then an item of it from its own pool ([`supply_pool`]),
/// [`supply_count`] units. An escort, a distress call and a supply job draw
/// their leg ([`ESCORT_LEG_M`] for an escort, [`JOB_LEG_M`] for the other
/// two); a recovery and a neutralize of the field read theirs off the body.
/// Every offer is priced by [`job_reward`] on a drawn fee of one to
/// [`FEE_STEPS`] times [`FEE_STEP_CR`]. A supply job drawn with an empty
/// pool posts a procurement instead, and so does an offer whose leg
/// `spawns` says cannot be laid ([`JobSpawns::leg_fits`]); a wreck or a hull
/// is named once per board.
///
/// Each slot's draws come off its own `WyRand`, seeded from the world seed,
/// the station id, the slot and its posting, in a fixed number, so the same
/// inputs draw the same offers in every process, and a renewed slot draws
/// afresh. A catalog with no item of the wanted categories draws from every
/// item that is not contraband. A reward past a credit balance saturates.
///
/// `fitted` is the hull every one of these offers must fit
/// ([`plan_job_hull_fit`]), `None` when no hull is asked for: the starter
/// board passes the player's. A slot whose drawn offer that hull cannot do
/// draws again: one more number of the slot's own stream picks, by the
/// mix's weights, among the kinds whose offer on this slot the hull can do.
/// A procurement the hold cannot take whole is cut to a stack it takes
/// ([`cut_procurement`]); only that offer may repeat an asked item or leave
/// the wanted categories. A hull that can do no kind of the mix keeps the
/// draw.
///
/// # Panics
///
/// When `ids` is empty, spans stations, repeats a slot or names one past
/// the board, when the catalog is empty or holds contraband alone: a board
/// always has an item to ask for; and when `spawns` gives a wreck an empty
/// hold: every generated hull carries goods.
#[expect(
    clippy::too_many_arguments,
    reason = "one pure draw: the seed, the slots, the cell, the poster's advancement, the catalog, the mix, the field, the spawned targets, the standing offers and the fitted hull"
)]
pub fn station_job_offers(
    seed: u32,
    ids: &[JobId],
    clusters: &[ClusterType],
    advancement: f32,
    items: &GameItems,
    mix: JobMixType,
    field: &JobField,
    spawns: &JobSpawns<'_>,
    standing: &[Job],
    fitted: Option<JobHullFit>,
) -> Vec<Job> {
    let station = &ids
        .first()
        .expect("station_job_offers: no slot to draw")
        .poster;
    for (index, id) in ids.iter().enumerate() {
        assert!(
            id.poster == *station
                && id
                    .slot_posting()
                    .is_some_and(|(slot, _)| slot < JOBS_PER_BOARD)
                && ids[..index]
                    .iter()
                    .all(|other| other.slot_posting().map(|(slot, _)| slot)
                        != id.slot_posting().map(|(slot, _)| slot)),
            "station_job_offers: '{id}' is not a slot of its own on the board of '{station}'"
        );
    }
    let wanted = wanted_categories(clusters);
    let standing_items: Vec<&ItemDesignId> = standing.iter().flat_map(Job::item_ids).collect();
    let standing_bodies: Vec<&GeneratedBodyId> =
        standing.iter().filter_map(Job::located_body).collect();
    let mut pool: Vec<&ItemDesignId> = items
        .iter()
        .filter(|design| wanted.contains(&design.category))
        .map(|design| &design.id)
        .collect();
    if pool.is_empty() {
        // Every item a lawful market deals in: no contraband, since a board
        // is drawn without its station's law, and no craft-only item.
        pool = items
            .iter()
            .filter(|design| market_deals_in(design, true))
            .map(|design| &design.id)
            .collect();
    }
    assert!(
        !pool.is_empty(),
        "station_job_offers: '{station}' draws from an empty catalog"
    );
    let unasked: Vec<&ItemDesignId> = pool
        .iter()
        .copied()
        .filter(|item| !standing_items.contains(item))
        .collect();
    if !unasked.is_empty() {
        pool = unasked;
    }
    let mut board = BoardPool {
        items,
        advancement,
        spawns,
        pool,
        wrecks: field
            .wrecks
            .iter()
            .filter(|wreck| {
                !standing_bodies.contains(&&wreck.id)
                    && wreck.stacks.iter().any(|(_, count)| *count > 0)
            })
            .collect(),
        hostiles: field
            .hostiles
            .iter()
            .filter(|hull| !standing_bodies.contains(&&hull.id))
            .collect(),
        supplies: supply_pool(items),
        own_legs: standing
            .iter()
            .filter(|job| job.spawns_target())
            .filter_map(|job| match job.kind {
                JobType::Recover { .. } => Some((JobKindType::Recover, job.leg_m)),
                JobType::Neutralize { .. } => Some((JobKindType::Neutralize, job.leg_m)),
                JobType::Procure { .. }
                | JobType::Escort { .. }
                | JobType::Distress { .. }
                | JobType::Supply { .. } => None,
            })
            .collect(),
    };
    ids.iter()
        .map(|id| {
            let draw = SlotDraw::of(seed, id, mix, advancement);
            let drawn = board.posting(id, draw, draw.kind).unwrap_or_else(|| {
                board
                    .posting(id, draw, JobKindType::Procure)
                    .expect("a procurement always posts")
            });
            let (posting, taken) = match fitted {
                Some(fit) if hull_fit(&drawn.0.kind, items, fit).is_err() => {
                    board.redraw(id, draw, mix, fit).unwrap_or(drawn)
                }
                _ => drawn,
            };
            let job = posting.job(id.clone(), draw.fee, advancement, items);
            if job.spawned_bodies().is_empty() || (spawns.leg_fits)(&job) {
                board.take(taken);
                return job;
            }
            let (posting, taken) = board
                .posting(id, draw, JobKindType::Procure)
                .expect("a procurement always posts");
            board.take(taken);
            posting.job(id.clone(), draw.fee, advancement, items)
        })
        .collect()
}

/// What one board's slots draw from, in slot order: the items no offer of
/// the board asks for yet, the field's wrecks and hostiles none names yet,
/// the supply pool, the poster's own targets and the legs the own targets
/// of the board already stand at.
struct BoardPool<'a> {
    items: &'a GameItems,
    advancement: f32,
    spawns: &'a JobSpawns<'a>,
    pool: Vec<&'a ItemDesignId>,
    wrecks: Vec<&'a JobWreck>,
    hostiles: Vec<&'a JobHull>,
    supplies: Vec<&'a ItemDesign>,
    /// The kind and leg of every own-target offer on the board: the
    /// standing ones and the ones this pass posted. Two own targets of one
    /// kind carry the same name, so the leg is what tells their rows apart.
    own_legs: Vec<(JobKindType, u32)>,
}

/// What a posting takes out of its [`BoardPool`], so no later slot of the
/// board names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TakenType {
    /// Nothing: the last item of the pool, which a small pool repeats, or
    /// a kind that draws from no pool.
    Nothing,
    /// The leg of an own target of this kind, in meters.
    OwnLeg(JobKindType, u32),
    /// The item at this place of the pool.
    Item(usize),
    /// The wreck at this place of the field's wrecks.
    Wreck(usize),
    /// The hull at this place of the field's hostiles.
    Hostile(usize),
}

impl<'a> BoardPool<'a> {
    /// What the slot `id` posts for `kind` on `draw`, and what that takes
    /// out of the pool once it is posted ([`BoardPool::take`]). `None` for
    /// a supply job while the supply pool is empty.
    fn posting(
        &self,
        id: &JobId,
        draw: SlotDraw,
        kind: JobKindType,
    ) -> Option<(Posting, TakenType)> {
        let pick = draw.pick as usize;
        Some(match kind {
            JobKindType::Procure => {
                let at = pick % self.pool.len();
                let taken = if self.pool.len() > 1 {
                    TakenType::Item(at)
                } else {
                    TakenType::Nothing
                };
                let item = self.pool[at];
                let count = procure_count(self.items.design(item), draw.count);
                (procurement(item, count), taken)
            }
            JobKindType::Recover if self.wrecks.is_empty() => {
                let stacks = (self.spawns.wreck_hold)(id);
                let stacks: Vec<&(ItemDesignId, u32)> =
                    stacks.iter().filter(|(_, count)| *count > 0).collect();
                assert!(
                    !stacks.is_empty(),
                    "station_job_offers: the own wreck of '{id}' holds nothing"
                );
                let (item, count) = stacks[(draw.pick / 7) as usize % stacks.len()].clone();
                let leg_m = self.own_leg_m(kind, draw, JOB_LEG_M);
                let posting = Posting {
                    kind: JobType::Recover {
                        wreck: id.spawned_body("wreck", 0),
                        wreck_name: self.spawns.wreck_name.clone(),
                        item,
                        count,
                    },
                    leg_m,
                    threat: 0,
                };
                (posting, TakenType::OwnLeg(kind, leg_m))
            }
            JobKindType::Recover => {
                let at = pick % self.wrecks.len();
                let wreck = self.wrecks[at];
                let stacks: Vec<&(ItemDesignId, u32)> = wreck
                    .stacks
                    .iter()
                    .filter(|(_, count)| *count > 0)
                    .collect();
                let (item, count) = stacks[(draw.pick / 7) as usize % stacks.len()].clone();
                let posting = Posting {
                    kind: JobType::Recover {
                        wreck: wreck.id.clone(),
                        wreck_name: wreck.name.clone(),
                        item,
                        count,
                    },
                    leg_m: wreck.leg_m,
                    threat: 0,
                };
                (posting, TakenType::Wreck(at))
            }
            JobKindType::Escort => (
                escort_posting(id, draw, self.advancement),
                TakenType::Nothing,
            ),
            JobKindType::Distress => (distress_posting(id, draw), TakenType::Nothing),
            JobKindType::Supply => {
                if self.supplies.is_empty() {
                    return None;
                }
                (supply_posting(id, draw, &self.supplies), TakenType::Nothing)
            }
            JobKindType::Neutralize if self.hostiles.is_empty() => {
                let leg_m = self.own_leg_m(kind, draw, NEUTRALIZE_LEG_M);
                let posting = Posting {
                    kind: JobType::Neutralize {
                        hull: id.spawned_body("raider", 0),
                        hull_name: self.spawns.raider_name.clone(),
                    },
                    leg_m,
                    threat: escort_raider_weapons(self.advancement),
                };
                (posting, TakenType::OwnLeg(kind, leg_m))
            }
            JobKindType::Neutralize => {
                let at = pick % self.hostiles.len();
                let hull = self.hostiles[at];
                let posting = Posting {
                    kind: JobType::Neutralize {
                        hull: hull.id.clone(),
                        hull_name: hull.name.clone(),
                    },
                    leg_m: hull.leg_m,
                    threat: hull.weapons,
                };
                (posting, TakenType::Hostile(at))
            }
        })
    }

    /// The leg an own target of `kind` stands at: the slot's pick among the
    /// [`JOB_LEG_STEP_M`] steps of `range` no other own target of the kind on
    /// the board stands at. Every range holds more steps than a board has
    /// slots, so one is always free.
    fn own_leg_m(&self, kind: JobKindType, draw: SlotDraw, range: (u32, u32)) -> u32 {
        let (shortest, longest) = range;
        let free: Vec<u32> = (shortest..=longest)
            .step_by(JOB_LEG_STEP_M as usize)
            .filter(|leg| !self.own_legs.contains(&(kind, *leg)))
            .collect();
        assert!(
            !free.is_empty(),
            "station_job_offers: every leg of {range:?} holds an own target of the board"
        );
        free[draw.leg_pick as usize % free.len()]
    }

    /// What the slot `id` posts in place of a drawn offer a hull of `fit`
    /// cannot do: the number `draw` keeps for it picks, by the weights of
    /// `mix`, among the kinds whose offer on this slot the hull can do. A
    /// procurement the hold cannot take whole stands in as its cut
    /// ([`cut_procurement`]). `None` for a hull that can do no kind of the
    /// mix.
    fn redraw(
        &self,
        id: &JobId,
        draw: SlotDraw,
        mix: JobMixType,
        fit: JobHullFit,
    ) -> Option<(Posting, TakenType)> {
        let fits =
            |posting: &(Posting, TakenType)| hull_fit(&posting.0.kind, self.items, fit).is_ok();
        let mut weights = mix.weights();
        let mut postings: [Option<(Posting, TakenType)>; 6] = Default::default();
        for (at, kind) in JobKindType::ALL.into_iter().enumerate() {
            if weights[at] == 0 {
                continue;
            }
            let mut posting = self.posting(id, draw, kind).filter(fits);
            if posting.is_none() && kind == JobKindType::Procure {
                posting = cut_procurement(draw, &self.pool, self.items, fit);
            }
            if posting.is_none() {
                weights[at] = 0;
            }
            postings[at] = posting;
        }
        let kind = pick_kind(weights, draw.redraw)?;
        postings[JobKindType::ALL
            .iter()
            .position(|other| *other == kind)
            .expect("ALL lists every kind")]
        .take()
    }

    /// Take what a posted offer named out of the pool.
    fn take(&mut self, taken: TakenType) {
        match taken {
            TakenType::Nothing => {}
            TakenType::OwnLeg(kind, leg_m) => self.own_legs.push((kind, leg_m)),
            TakenType::Item(at) => {
                self.pool.swap_remove(at);
            }
            TakenType::Wreck(at) => {
                self.wrecks.swap_remove(at);
            }
            TakenType::Hostile(at) => {
                self.hostiles.swap_remove(at);
            }
        }
    }
}

/// What one slot posts before it is priced: the kind and the two posting
/// facts the reward reads.
#[derive(Debug, PartialEq, Eq)]
struct Posting {
    kind: JobType,
    leg_m: u32,
    threat: u32,
}

impl Posting {
    /// The job the slot `id` posts for this, handed in at its poster and
    /// priced by [`job_reward`] on the drawn `fee_cr` at the poster's
    /// `advancement`.
    fn job(self, id: JobId, fee_cr: u32, advancement: f32, items: &GameItems) -> Job {
        let reward = job_reward(
            &self.kind,
            self.leg_m,
            self.threat,
            advancement,
            fee_cr,
            items,
        );
        Job {
            target: id.poster.clone(),
            id,
            kind: self.kind,
            leg_m: self.leg_m,
            threat: self.threat,
            reward,
        }
    }
}

/// One slot's draws: a fixed number off the slot's own `WyRand`, whatever
/// the kind decides, so the same slot reads the same numbers every time.
///
/// Public with its kind alone, so a board census can read what a slot drew
/// before the starter board draws it again ([`station_job_offers`]).
#[derive(Clone, Copy, Debug)]
pub struct SlotDraw {
    /// The kind the mix drew, before the starter board's second draw.
    pub kind: JobKindType,
    fee: u32,
    pick: u32,
    count: u32,
    cargo_cr: u32,
    raiders: u32,
    /// Picks the leg of an escort, a distress call, a supply job and a
    /// recovery's or a neutralize's own target ([`leg_m`](Self::leg_m)).
    leg_pick: u32,
    /// Picks the kind a starter board posts in place of one the hull cannot
    /// do ([`BoardPool::redraw`]).
    redraw: u32,
}

impl SlotDraw {
    /// The draws of the slot job `id` on a world of `seed` under `mix`, at a
    /// station whose civilization has `advancement`. A new draw goes last,
    /// so the draws before it keep their numbers.
    ///
    /// # Panics
    ///
    /// When `id` is not a slot id.
    pub fn of(seed: u32, id: &JobId, mix: JobMixType, advancement: f32) -> Self {
        let (slot, posting) = id.slot_posting().expect("checked by the caller: a slot id");
        let key = Fnv64::new()
            .write(&seed.to_le_bytes())
            .write(b"station_jobs")
            .write(id.poster.to_string().as_bytes())
            .write(&slot.to_le_bytes())
            .write(&posting.to_le_bytes())
            .finish();
        let mut rng = WyRand::from_seed(key.to_le_bytes());
        Self {
            kind: mix.draw(&mut rng),
            fee: draw_job_fee(&mut rng),
            pick: rng.random_range(0..u32::MAX),
            count: draw_supply_count(&mut rng),
            cargo_cr: rng.random_range(ESCORT_CARGO_CR.0..=ESCORT_CARGO_CR.1),
            raiders: draw_escort_raiders(advancement, &mut rng),
            leg_pick: rng.random_range(0..u32::MAX),
            redraw: rng.random_range(0..u32::MAX),
        }
    }

    /// The leg the slot draws from `range`, in meters: one of its
    /// [`JOB_LEG_STEP_M`] steps, both ends included. Each kind maps the one
    /// pick onto its own range, so a kind's range costs no draw.
    fn leg_m(self, range: (u32, u32)) -> u32 {
        let (shortest, longest) = range;
        shortest + self.leg_pick % ((longest - shortest) / JOB_LEG_STEP_M + 1) * JOB_LEG_STEP_M
    }
}

/// The flat fee one job adds to its base: one draw off `rng`, one to
/// [`FEE_STEPS`] steps of [`FEE_STEP_CR`].
pub(crate) fn draw_job_fee(rng: &mut WyRand) -> u32 {
    rng.random_range(1..=FEE_STEPS) * FEE_STEP_CR
}

/// The price lots a procurement or a supply job asks for: one draw off
/// `rng` inside [`PROCURE_COUNT`].
pub(crate) fn draw_supply_count(rng: &mut WyRand) -> u32 {
    rng.random_range(PROCURE_COUNT.0..=PROCURE_COUNT.1)
}

/// How many units of `design` a board procurement asks for on a draw of
/// `drawn`: the draw itself, or that many lots of [`RAW_PROCURE_LOT`] for
/// raw material. A refined material asks single units, like a part.
fn procure_count(design: &ItemDesign, drawn: u32) -> u32 {
    match design.category {
        ItemCategoryType::Raw => drawn.saturating_mul(RAW_PROCURE_LOT),
        ItemCategoryType::Material
        | ItemCategoryType::Food
        | ItemCategoryType::Ammo
        | ItemCategoryType::Repair
        | ItemCategoryType::Parts
        | ItemCategoryType::Contraband
        | ItemCategoryType::Research => drawn,
    }
}

/// A procurement of `count` units of `item`: no leg, no threat.
fn procurement(item: &ItemDesignId, count: u32) -> Posting {
    Posting {
        kind: JobType::Procure {
            item: item.clone(),
            count,
        },
        leg_m: 0,
        threat: 0,
    }
}

/// The escort `id` posts on `draw` at a station whose civilization has
/// `advancement`: the drawn cargo aboard its hauler, the drawn raiders lying
/// in wait on the drawn leg ([`ESCORT_LEG_M`]), and the raiders' weapons as
/// its threat ([`escort_raider_weapons`]).
fn escort_posting(id: &JobId, draw: SlotDraw, advancement: f32) -> Posting {
    Posting {
        kind: JobType::Escort {
            hauler: id.spawned_body("hauler", 0),
            cargo_cr: draw.cargo_cr,
            raiders: draw.raiders,
        },
        leg_m: draw.leg_m(ESCORT_LEG_M),
        threat: draw.raiders * escort_raider_weapons(advancement),
    }
}

/// The distress call `id` posts on `draw`: its caller at the end of the
/// drawn leg.
fn distress_posting(id: &JobId, draw: SlotDraw) -> Posting {
    Posting {
        kind: JobType::Distress {
            caller: id.spawned_body("caller", 0),
        },
        leg_m: draw.leg_m(JOB_LEG_M),
        threat: 0,
    }
}

/// The items a supply job may ask for, in id order: the medkit and every
/// food, ammunition and repair item, and every raw, material or parts item that asks
/// at most [`SUPPLY_RUN_ASK_MAX_CR`] a unit; each lighter than
/// [`SUPPLY_MASS_CAP_G`] a unit. Never contraband: a board is drawn without
/// its station's law. Never a research pack, which no market prices.
///
/// Owner decision 2026-11-13.
pub(crate) fn supply_pool(items: &GameItems) -> Vec<&ItemDesign> {
    items
        .iter()
        .filter(|design| {
            let wanted = match design.category {
                ItemCategoryType::Food | ItemCategoryType::Ammo | ItemCategoryType::Repair => true,
                ItemCategoryType::Raw | ItemCategoryType::Material | ItemCategoryType::Parts => {
                    design.traded_price().buy_cr(1) <= u64::from(SUPPLY_RUN_ASK_MAX_CR)
                }
                ItemCategoryType::Contraband | ItemCategoryType::Research => false,
            };
            wanted && design.mass_g <= SUPPLY_MASS_CAP_G
        })
        .collect()
}

/// How many units of `design` a supply job asks for on a draw of `drawn`:
/// `drawn` price lots, so PDC rounds come by the hundred, cut to the most
/// [`SUPPLY_MASS_CAP_G`] carries, never below one. An item of the pool
/// ([`supply_pool`]) weighs at most the cap, so the stack never outweighs
/// it.
fn supply_count(design: &ItemDesign, drawn: u32) -> u32 {
    drawn
        .saturating_mul(design.traded_price().lot)
        .min(SUPPLY_MASS_CAP_G / design.mass_g)
        .max(1)
}

/// The stack a supply job asks for from `pool` ([`supply_pool`], not
/// empty) on the draws `pick` and `count`: the design and how many units.
/// The pick takes a framing among the ones the pool fills, in
/// [`SupplyFramingType`] order, then an item of it, so a pool rich in raw
/// material does not crowd out the rescue.
pub(crate) fn pick_supply_stack<'a>(
    pool: &[&'a ItemDesign],
    pick: u32,
    count: u32,
) -> (&'a ItemDesign, u32) {
    let framings: Vec<SupplyFramingType> = SupplyFramingType::ALL
        .into_iter()
        .filter(|framing| {
            pool.iter()
                .any(|design| SupplyFramingType::of(design) == *framing)
        })
        .collect();
    let framing = framings[pick as usize % framings.len()];
    let framed: Vec<&'a ItemDesign> = pool
        .iter()
        .copied()
        .filter(|design| SupplyFramingType::of(design) == framing)
        .collect();
    let design = framed[(pick / 7) as usize % framed.len()];
    (design, supply_count(design, count))
}

/// The supply job `id` posts on `draw` from `pool` ([`supply_pool`], not
/// empty), its caller at the end of the drawn leg, asking for the stack
/// [`pick_supply_stack`] takes.
fn supply_posting(id: &JobId, draw: SlotDraw, pool: &[&ItemDesign]) -> Posting {
    let (design, count) = pick_supply_stack(pool, draw.pick, draw.count);
    Posting {
        kind: JobType::Supply {
            caller: id.spawned_body("caller", 0),
            item: design.id.clone(),
            count,
        },
        leg_m: draw.leg_m(JOB_LEG_M),
        threat: 0,
    }
}

/// The procurement a hull of `fit` can stow when the drawn one outweighs
/// its hold, from `draw`: an item of `pool` whose least stack the hold
/// takes, else any catalog item a lawful market deals in, at the drawn count
/// ([`procure_count`]) or the most under it the hold takes, and its place
/// in `pool` to take.
/// `None` when the hold takes the least stack of no item.
fn cut_procurement(
    draw: SlotDraw,
    pool: &[&ItemDesignId],
    items: &GameItems,
    fit: JobHullFit,
) -> Option<(Posting, TakenType)> {
    let hold = u64::from(fit.hold_capacity_g);
    let mass_g = |item: &ItemDesignId, drawn: u32| {
        let design = items.design(item);
        design.stack_mass_g(procure_count(design, drawn))
    };
    let stowed = |item: &ItemDesignId| mass_g(item, PROCURE_COUNT.0) <= hold;
    let mut stowable: Vec<&ItemDesignId> =
        pool.iter().copied().filter(|item| stowed(item)).collect();
    if stowable.is_empty() {
        stowable = items
            .iter()
            .filter(|design| market_deals_in(design, true))
            .map(|design| &design.id)
            .filter(|item| stowed(item))
            .collect();
    }
    if stowable.is_empty() {
        return None;
    }
    let item = stowable[draw.pick as usize % stowable.len()];
    let drawn = (PROCURE_COUNT.0..=draw.count)
        .rev()
        .find(|drawn| mass_g(item, *drawn) <= hold)
        .expect("the stowable items hold their least stack");
    let count = procure_count(items.design(item), drawn);
    let taken = match pool.iter().position(|other| *other == item) {
        Some(at) if pool.len() > 1 => TakenType::Item(at),
        Some(_) | None => TakenType::Nothing,
    };
    Some((procurement(item, count), taken))
}

/// Why an accept changes nothing, in check order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobAcceptRefusalType {
    /// The ship is not docked at a living station that posts jobs. Read for
    /// a station job only.
    NotDocked,
    /// The docked station is not the job's poster. Read for a station job
    /// only.
    NotPostedHere,
    /// The player holds the job already.
    AlreadyHeld,
    /// The player completed the job already.
    AlreadyDone,
    /// The offer's window passed, its slot renewed since the board was
    /// read, or the player dropped the job: the station no longer offers it.
    Expired,
    /// The wreck no longer carries the stack, or the hull is gone or
    /// neutralized already: the job cannot be done.
    TargetGone,
}

/// Plan accepting `job` while docked at the generated station `docked`,
/// `None` while the ship is not docked at a living station posting jobs,
/// against the player's `jobs`. `expired` is whether the offer's window has
/// passed ([`SlotPosting::is_expired`]); `target_standing` is whether the
/// wreck of a recovery still carries its stack, or the hull of a neutralize
/// still stands un-neutralized, read for those two kinds only, and not for
/// a job whose target is its own ([`Job::spawns_target`]): the accept puts
/// that body in the world. A refusal changes nothing.
///
/// A hail job ([`JobSourceType::Hail`]) is offered in space, so `docked` is
/// not read for it: every other rule stands. [`plan_hail_accept`] plans one
/// with the hull's fit.
pub fn plan_job_accept(
    job: &Job,
    docked: Option<&GeneratedBodyId>,
    jobs: &Jobs,
    expired: bool,
    target_standing: bool,
) -> Result<(), JobAcceptRefusalType> {
    if !job.id.is_hail() {
        let docked = docked.ok_or(JobAcceptRefusalType::NotDocked)?;
        if docked != job.posted_by() {
            return Err(JobAcceptRefusalType::NotPostedHere);
        }
    }
    if jobs.holds(&job.id) {
        return Err(JobAcceptRefusalType::AlreadyHeld);
    }
    if jobs.is_completed(&job.id) {
        return Err(JobAcceptRefusalType::AlreadyDone);
    }
    if expired || jobs.is_dropped(&job.id) {
        return Err(JobAcceptRefusalType::Expired);
    }
    let located = matches!(
        job.kind,
        JobType::Recover { .. } | JobType::Neutralize { .. }
    );
    if located && !job.spawns_target() && !target_standing {
        return Err(JobAcceptRefusalType::TargetGone);
    }
    Ok(())
}

/// What a list says about an offer with `remaining_seconds` of play left:
/// `expires in 20 min` from a minute up, rounded up to the minute, `expires
/// in 45 s` under a minute, rounded up to the second, `expired` at zero and
/// below.
pub fn offer_deadline_text(remaining_seconds: f64) -> String {
    if remaining_seconds <= 0.0 {
        "expired".to_string()
    } else if remaining_seconds >= 60.0 {
        // Whole seconds first: float residue a hair above a full minute
        // would otherwise round the minutes up by one.
        format!(
            "expires in {} min",
            (remaining_seconds.round() / 60.0).ceil()
        )
    } else {
        format!("expires in {} s", remaining_seconds.ceil())
    }
}

/// What the player's hull can do, read off its live sections and its hold
/// for the board's gate ([`plan_job_hull_fit`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JobHullFit {
    /// The hold's whole capacity in grams, empty or not: the player can make
    /// room.
    pub hold_capacity_g: u32,
    /// A live docking section stands on the hull.
    pub has_clamp: bool,
    /// A live weapon section stands on the hull: a turret, a torpedo bay or
    /// a railgun.
    pub has_weapon: bool,
}

/// Why the current hull cannot do a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobHullRefusalType {
    /// A procurement's, a recovery's or a supply job's whole stack outweighs
    /// the hold.
    HoldTooSmall {
        /// The stack's mass.
        need_g: u64,
        /// The hold's capacity.
        have_g: u32,
    },
    /// A recovery, a distress call or a supply job docks with its target,
    /// and the hull has no docking section.
    NoClamp,
    /// An escort or a neutralize fights, and the hull has no weapon section.
    NoWeapon,
}

/// Plan whether a hull of `fit` can do `job`: a procurement needs hold
/// capacity for its whole stack, a distress call needs a docking section, a
/// recovery and a supply job need both, checked in that order, since the
/// recovery is done only with its whole stack aboard, and an escort and a
/// neutralize need a weapon section. A board lists a refused
/// job and greys its Accept with the refusal; the starter board posts none
/// for the hull it draws for.
///
/// Agent decision 2026-10-18 for owner review: the gate reads the hull, not
/// the start class and a timer, so an upgrade opens jobs by itself.
///
/// # Panics
///
/// When a procurement, a recovery or a supply job names an item the catalog
/// lacks: the board drew it from the catalog, and the save check refuses
/// one before a Load.
pub fn plan_job_hull_fit(
    job: &Job,
    items: &GameItems,
    fit: JobHullFit,
) -> Result<(), JobHullRefusalType> {
    hull_fit(&job.kind, items, fit)
}

/// [`plan_job_hull_fit`] over the kind alone: the gate reads nothing else of
/// a job, so a board's draw judges a posting before it is priced.
fn hull_fit(kind: &JobType, items: &GameItems, fit: JobHullFit) -> Result<(), JobHullRefusalType> {
    let holds = |item: &ItemDesignId, count: u32| {
        let need_g = items.design(item).stack_mass_g(count);
        if need_g > u64::from(fit.hold_capacity_g) {
            return Err(JobHullRefusalType::HoldTooSmall {
                need_g,
                have_g: fit.hold_capacity_g,
            });
        }
        Ok(())
    };
    match kind {
        JobType::Procure { item, count } => holds(item, *count)?,
        JobType::Recover { item, count, .. } | JobType::Supply { item, count, .. } => {
            holds(item, *count)?;
            if !fit.has_clamp {
                return Err(JobHullRefusalType::NoClamp);
            }
        }
        JobType::Distress { .. } => {
            if !fit.has_clamp {
                return Err(JobHullRefusalType::NoClamp);
            }
        }
        JobType::Escort { .. } | JobType::Neutralize { .. } => {
            if !fit.has_weapon {
                return Err(JobHullRefusalType::NoWeapon);
            }
        }
    }
    Ok(())
}

/// Why accepting a board offer changes nothing, in check order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardAcceptRefusalType {
    /// The hull cannot do the job ([`plan_job_hull_fit`]). First: it is the
    /// cause the player can act on.
    Hull(JobHullRefusalType),
    /// An accept rule refuses ([`plan_job_accept`]).
    Accept(JobAcceptRefusalType),
}

/// Plan accepting the board offer `job` with a hull of `fit`: the hull gate
/// ([`plan_job_hull_fit`]), then the accept rules ([`plan_job_accept`], which
/// documents `docked`, `expired` and `target_standing`). The Jobs pane gates
/// Accept on this plan and the accept command applies it, so a row the pane
/// greys is a command the board refuses. A refusal changes nothing.
///
/// # Panics
///
/// When a procurement or a supply job names an item the catalog lacks
/// ([`plan_job_hull_fit`]).
pub fn plan_board_accept(
    job: &Job,
    docked: Option<&GeneratedBodyId>,
    jobs: &Jobs,
    expired: bool,
    target_standing: bool,
    items: &GameItems,
    fit: JobHullFit,
) -> Result<(), BoardAcceptRefusalType> {
    plan_job_hull_fit(job, items, fit).map_err(BoardAcceptRefusalType::Hull)?;
    plan_job_accept(job, docked, jobs, expired, target_standing)
        .map_err(BoardAcceptRefusalType::Accept)
}

/// Why accepting a hail offer changes nothing, in check order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HailAcceptRefusalType {
    /// An accept rule refuses ([`plan_job_accept`]). A job no hull hailed
    /// with reads [`JobAcceptRefusalType::NotDocked`]: it is accepted at its
    /// station.
    Accept(JobAcceptRefusalType),
    /// The hull cannot do the job ([`plan_job_hull_fit`]).
    Hull(JobHullRefusalType),
}

/// Plan accepting the hail offer `job` in space, docked or not, against the
/// player's `jobs` with a hull of `fit`. `expired` is whether the offer no
/// longer stands: its window passed, the player declined it or its caller
/// is lost. The accept rules of [`plan_job_accept`] run first, then
/// [`plan_job_hull_fit`]: nothing gates a hail that does not gate a board
/// offer, but the hull's fit is checked here because no greyed board row
/// stands between the player and an accept by docking with the caller. A
/// refusal changes nothing.
///
/// # Panics
///
/// When a supply offer names an item the catalog lacks
/// ([`plan_job_hull_fit`]).
pub fn plan_hail_accept(
    job: &Job,
    jobs: &Jobs,
    expired: bool,
    items: &GameItems,
    fit: JobHullFit,
) -> Result<(), HailAcceptRefusalType> {
    // A hail job is a distress call or a supply job ([`Job::validate`]), and
    // neither reads a standing target.
    plan_job_accept(job, None, jobs, expired, true).map_err(HailAcceptRefusalType::Accept)?;
    plan_job_hull_fit(job, items, fit).map_err(HailAcceptRefusalType::Hull)
}

/// What paying a done hail job does: the reward and the balance after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HailPayPlan {
    /// The reward paid, [`JobReward::total_cr`].
    pub reward_cr: u32,
    /// The player's balance after: before, plus the reward.
    pub own_cr: u32,
}

/// Plan paying the held hail job `job` where it was done, from a balance of
/// `own_cr`; `done` is whether the player's record lists the job done
/// ([`Jobs::is_done`]). The payment is one-sided: the caller hull keeps no
/// balance to pay from, so only the player's moves. A refusal changes
/// nothing: [`JobHandInRefusalType::NotDocked`] for a job no hull hailed
/// with, which pays docked at its station ([`plan_job_hand_in`]),
/// [`JobHandInRefusalType::NotDone`] while the work is not done and
/// [`JobHandInRefusalType::CreditOverflow`] when the balance after would
/// not fit.
pub fn plan_hail_pay(
    job: &Job,
    own_cr: u32,
    done: bool,
) -> Result<HailPayPlan, JobHandInRefusalType> {
    if !job.id.is_hail() {
        return Err(JobHandInRefusalType::NotDocked);
    }
    if !done {
        return Err(JobHandInRefusalType::NotDone);
    }
    let reward_cr = job.reward.total_cr();
    let own_cr = own_cr
        .checked_add(reward_cr)
        .ok_or(JobHandInRefusalType::CreditOverflow)?;
    Ok(HailPayPlan { reward_cr, own_cr })
}

/// Plan handing the held, undone hail job `job` in from `hold` while docked
/// with the body `docked`, `None` while the ship is docked with nothing: the
/// work the dock with the caller does, asked for again while that dock
/// holds, so goods that came aboard after the clamp closed need no second
/// dock. A distress call asks nothing more; a supply job asks its whole
/// stack ([`plan_job_supply`]). A refusal changes nothing:
/// [`JobHandInRefusalType::NotDocked`] for a job no hull hailed with and
/// while docked with nothing, [`JobHandInRefusalType::WrongStation`] docked
/// with any body but the caller and [`JobHandInRefusalType::ShortItems`]
/// while the hold is short. Allowed, the open world does the job and pays
/// it ([`plan_hail_pay`]).
///
/// # Panics
///
/// When a hail job is neither a distress call nor a supply job
/// ([`Job::validate`] refuses one).
pub fn plan_hail_hand_in(
    job: &Job,
    docked: Option<&GeneratedBodyId>,
    hold: &ShipInventory,
) -> Result<(), JobHandInRefusalType> {
    if !job.id.is_hail() {
        return Err(JobHandInRefusalType::NotDocked);
    }
    let docked = docked.ok_or(JobHandInRefusalType::NotDocked)?;
    if *docked != job.id.poster {
        return Err(JobHandInRefusalType::WrongStation {
            needed: job.id.poster.clone(),
        });
    }
    match &job.kind {
        JobType::Distress { .. } => Ok(()),
        JobType::Supply { item, count, .. } => {
            plan_job_supply(hold, item, *count).map_err(|refusal| match refusal {
                SupplyRefusalType::ShortItems { item, need, have } => {
                    JobHandInRefusalType::ShortItems { item, need, have }
                }
            })
        }
        JobType::Procure { .. }
        | JobType::Recover { .. }
        | JobType::Escort { .. }
        | JobType::Neutralize { .. } => {
            unreachable!("a hail job is a distress call or a supply job")
        }
    }
}

/// The docked station a hand-in reads: its id and its balance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobHandInPartner {
    /// The station's generated id.
    pub id: GeneratedBodyId,
    /// The station's credits.
    pub credits_cr: u32,
}

/// Why a hand-in changes nothing, in check order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobHandInRefusalType {
    /// The ship is not docked at a living station that posts jobs.
    NotDocked,
    /// The docked station is not the job's target.
    WrongStation {
        /// The station the job hands in at.
        needed: GeneratedBodyId,
    },
    /// The hold carries fewer units than the procurement asks, or fewer
    /// units taken off its wreck than the recovery asks
    /// ([`Jobs::recovered`]).
    ShortItems {
        /// The item wanted.
        item: ItemDesignId,
        /// Units wanted.
        need: u32,
        /// Units in the hold.
        have: u32,
    },
    /// The event job's work is not done yet ([`Jobs::is_done`]).
    NotDone,
    /// The station's balance does not cover the reward.
    StationCannotPay {
        /// The reward.
        need: u32,
        /// The station's balance.
        have: u32,
    },
    /// The player's balance after the reward would not fit.
    CreditOverflow,
}

/// What an allowed hand-in does: the goods it takes and the balances after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobHandInPlan {
    /// The item and units taken out of the hold, for a procurement; a
    /// located job takes nothing, a supply job's dock having taken its
    /// goods.
    pub goods: Option<(ItemDesignId, u32)>,
    /// The reward paid.
    pub reward_cr: u32,
    /// The player's balance after: before, plus the reward.
    pub own_cr: u32,
    /// The station's balance after: before, less the reward.
    pub station_cr: u32,
}

/// Plan handing `job` in while docked with `partner`, `None` while the ship
/// is not docked at a living station posting jobs, from `hold` with a
/// balance of `own_cr`; `jobs` is the player's record, read for an event
/// job's done mark ([`Jobs::is_done`]) and a recovery's units taken off its
/// wreck ([`Jobs::recovered`]). Checks run in [`JobHandInRefusalType`]
/// order. A refusal changes nothing. A recovery takes nothing out of the
/// hold: it asks that its taken units are still aboard, which is all its
/// readiness is ([`Jobs::is_ready`]). A hail job is
/// refused at every station: its target is its caller, and it pays where it
/// is done ([`plan_hail_pay`]).
pub fn plan_job_hand_in(
    job: &Job,
    partner: Option<&JobHandInPartner>,
    hold: &ShipInventory,
    own_cr: u32,
    jobs: &Jobs,
) -> Result<JobHandInPlan, JobHandInRefusalType> {
    let done = jobs.is_done(&job.id);
    let partner = partner.ok_or(JobHandInRefusalType::NotDocked)?;
    if partner.id != job.target {
        return Err(JobHandInRefusalType::WrongStation {
            needed: job.target.clone(),
        });
    }
    let goods = match &job.kind {
        JobType::Procure { item, count } => {
            let have = hold.count(item);
            if have < *count {
                return Err(JobHandInRefusalType::ShortItems {
                    item: item.clone(),
                    need: *count,
                    have,
                });
            }
            Some((item.clone(), *count))
        }
        JobType::Recover { item, count, .. } => {
            let have = jobs.recovered(job, Some(hold));
            if have < *count {
                return Err(JobHandInRefusalType::ShortItems {
                    item: item.clone(),
                    need: *count,
                    have,
                });
            }
            None
        }
        JobType::Escort { .. }
        | JobType::Distress { .. }
        | JobType::Neutralize { .. }
        | JobType::Supply { .. } => {
            if !done {
                return Err(JobHandInRefusalType::NotDone);
            }
            None
        }
    };
    let reward_cr = job.reward.total_cr();
    let Some(station_cr) = partner.credits_cr.checked_sub(reward_cr) else {
        return Err(JobHandInRefusalType::StationCannotPay {
            need: reward_cr,
            have: partner.credits_cr,
        });
    };
    let own_cr = own_cr
        .checked_add(reward_cr)
        .ok_or(JobHandInRefusalType::CreditOverflow)?;
    Ok(JobHandInPlan {
        goods,
        reward_cr,
        own_cr,
        station_cr,
    })
}

/// The fixed fee an offer refresh costs, docked at the station that posted
/// the slot: [`JobPostings::request_paid_refresh`] skips the wait the offer's
/// own window would otherwise leave on the slot. Named so a later balance
/// pass can author it per job or cluster without hunting the literal across
/// callers.
pub const JOB_OFFER_REFRESH_FEE_CR: u32 = 100;

/// Why an offer refresh changes nothing, in check order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobOfferRefreshRefusalType {
    /// The slot renewed since the command was raised: the posting `id`
    /// names is stale.
    Stale,
    /// The player holds the job: a held job is dropped, never refreshed.
    Held,
    /// The offer already expired: its slot renews on its own, so there is
    /// nothing left to pay for.
    Expired,
    /// The ship is not docked at the station that posted the offer.
    NotDocked,
    /// The player's balance is short of the fee.
    CreditsShort {
        /// The fee.
        need: u32,
        /// The player's balance.
        have: u32,
    },
    /// The station's balance after the fee would not fit.
    CreditOverflow,
}

/// What an allowed offer refresh moves: the balances after
/// [`JOB_OFFER_REFRESH_FEE_CR`] moves from the player to the station.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobOfferRefreshPlan {
    /// The fee paid, [`JOB_OFFER_REFRESH_FEE_CR`].
    pub fee_cr: u32,
    /// The player's balance after: before, less the fee.
    pub own_cr: u32,
    /// The station's balance after: before, plus the fee.
    pub station_cr: u32,
}

/// Plan a paid refresh of the current station offer `id`, with its slot
/// still on the posting `id` names (`current`, [`JobPostings::slot`]),
/// `held` whether the player already holds that job and `expired` whether
/// its window already passed ([`SlotPosting::is_expired`]), docked at
/// `docked`, from a balance of `own_cr` against the issuing station's
/// `station_cr`. Checks run in [`JobOfferRefreshRefusalType`] order. A
/// refusal changes nothing; an allowed plan does not itself mark the slot,
/// the caller still calls [`JobPostings::request_paid_refresh`].
pub fn plan_job_offer_refresh(
    id: &JobId,
    current: bool,
    held: bool,
    expired: bool,
    docked: Option<&GeneratedBodyId>,
    own_cr: u32,
    station_cr: u32,
) -> Result<JobOfferRefreshPlan, JobOfferRefreshRefusalType> {
    if !current {
        return Err(JobOfferRefreshRefusalType::Stale);
    }
    if held {
        return Err(JobOfferRefreshRefusalType::Held);
    }
    if expired {
        return Err(JobOfferRefreshRefusalType::Expired);
    }
    if docked != Some(&id.poster) {
        return Err(JobOfferRefreshRefusalType::NotDocked);
    }
    let own_cr = own_cr.checked_sub(JOB_OFFER_REFRESH_FEE_CR).ok_or(
        JobOfferRefreshRefusalType::CreditsShort {
            need: JOB_OFFER_REFRESH_FEE_CR,
            have: own_cr,
        },
    )?;
    let station_cr = station_cr
        .checked_add(JOB_OFFER_REFRESH_FEE_CR)
        .ok_or(JobOfferRefreshRefusalType::CreditOverflow)?;
    Ok(JobOfferRefreshPlan {
        fee_cr: JOB_OFFER_REFRESH_FEE_CR,
        own_cr,
        station_cr,
    })
}

#[cfg(test)]
mod tests {
    use nova_events::prelude::SectorCoord;

    use super::*;
    use crate::inventory::prelude::{ItemDesign, ItemMarketType};

    fn item(id: &str, category: ItemCategoryType, ask_cr: u32) -> ItemDesign {
        ItemDesign {
            id: id.into(),
            name: id.to_lowercase(),
            about: String::new(),
            category,
            mass_g: 1_000,
            market: ItemMarketType::Traded {
                lot: 1,
                ask_cr,
                bid_cr: ask_cr * 3 / 4,
            },
        }
    }

    fn catalog() -> GameItems {
        GameItems::new([
            item("IronOre", ItemCategoryType::Raw, 16),
            item("StoneOre", ItemCategoryType::Raw, 4),
            item("WaterIce", ItemCategoryType::Raw, 12),
            item("Rations", ItemCategoryType::Food, 8),
            item("Frame", ItemCategoryType::Parts, 60),
            item("HullPlate", ItemCategoryType::Repair, 40),
            item("Medkit", ItemCategoryType::Repair, 60),
            item("PdcRound", ItemCategoryType::Ammo, 4),
        ])
    }

    fn station(x: i32) -> GeneratedBodyId {
        GeneratedBodyId::new(SectorCoord::new(x, 0, 0), "cluster_0_0_0_station", 0)
    }

    fn body(stem: &str, index: u32) -> GeneratedBodyId {
        GeneratedBodyId::new(SectorCoord::new(1, 0, 0), stem, index)
    }

    /// Two wrecks and two hostiles to name.
    fn field() -> JobField {
        JobField {
            wrecks: vec![
                JobWreck {
                    id: body("cluster_1_0_0_hull", 2),
                    name: "Vell derelict".to_string(),
                    stacks: vec![("Frame".into(), 3), ("Rations".into(), 5)],
                    leg_m: 4_200,
                },
                JobWreck {
                    id: body("cluster_1_0_0_hull", 4),
                    name: "Harrow derelict".to_string(),
                    stacks: vec![("HullPlate".into(), 2)],
                    leg_m: 33_000,
                },
            ],
            hostiles: vec![
                JobHull {
                    id: body("cluster_1_0_0_hull", 0),
                    name: "Kessel armored".to_string(),
                    leg_m: 6_500,
                    weapons: 4,
                },
                JobHull {
                    id: body("cluster_1_0_0_hull", 1),
                    name: "Kessel scavenger".to_string(),
                    leg_m: 9_000,
                    weapons: 0,
                },
            ],
        }
    }

    /// The hold of every own wreck in these tests: two items every test
    /// catalog a board draws over carries.
    fn own_hold(_: &JobId) -> Vec<(ItemDesignId, u32)> {
        vec![("Medkit".into(), 4), ("PdcRound".into(), 6)]
    }

    /// What a poster of these tests spawns for a job with no field target.
    fn spawns() -> JobSpawns<'static> {
        JobSpawns {
            wreck_name: "Vell derelict".to_string(),
            wreck_hold: &own_hold,
            raider_name: "Vell raider".to_string(),
            leg_fits: &any_leg,
        }
    }

    /// The leg answer of the unbounded world: every leg can be laid.
    fn any_leg(_: &Job) -> bool {
        true
    }

    /// The ids of `station`'s first postings, in slot order.
    fn first_ids(station: &GeneratedBodyId) -> Vec<JobId> {
        (0..JOBS_PER_BOARD)
            .map(|slot| JobId::slot(station.clone(), slot, 0))
            .collect()
    }

    /// A board on the first postings with nothing standing.
    fn board(
        seed: u32,
        station: &GeneratedBodyId,
        clusters: &[ClusterType],
        items: &GameItems,
        mix: JobMixType,
        field: &JobField,
    ) -> Vec<Job> {
        station_job_offers(
            seed,
            &first_ids(station),
            clusters,
            0.0,
            items,
            mix,
            field,
            &spawns(),
            &[],
            None,
        )
    }

    /// The boards of many seeds for one mix, flattened.
    fn boards(mix: JobMixType, field: &JobField) -> Vec<Job> {
        let items = catalog();
        (0..60)
            .flat_map(|seed| {
                board(
                    seed,
                    &station(1),
                    &[ClusterType::AsteroidRich],
                    &items,
                    mix,
                    field,
                )
            })
            .collect()
    }

    fn kind_counts(jobs: &[Job]) -> [usize; 6] {
        let mut counts = [0; 6];
        for job in jobs {
            let at = match job.kind {
                JobType::Procure { .. } => 0,
                JobType::Recover { .. } => 1,
                JobType::Escort { .. } => 2,
                JobType::Distress { .. } => 3,
                JobType::Neutralize { .. } => 4,
                JobType::Supply { .. } => 5,
            };
            counts[at] += 1;
        }
        counts
    }

    #[test]
    fn a_board_is_the_same_for_its_seed_station_and_field_and_asks_the_cell_s_categories() {
        let items = catalog();
        let rocks = [ClusterType::AsteroidRich];
        let field = field();
        let posted = board(10, &station(1), &rocks, &items, JobMixType::Trade, &field);
        assert_eq!(posted.len(), JOBS_PER_BOARD as usize);
        assert_eq!(
            posted,
            board(10, &station(1), &rocks, &items, JobMixType::Trade, &field),
            "the same seed, station and field post the same board"
        );
        assert_ne!(
            posted,
            board(11, &station(1), &rocks, &items, JobMixType::Trade, &field),
            "another seed posts another board"
        );
        assert_ne!(
            posted,
            board(10, &station(2), &rocks, &items, JobMixType::Trade, &field),
            "another station posts another board"
        );
        for (slot, job) in posted.iter().enumerate() {
            job.validate().unwrap();
            assert_eq!(job.id.slot_posting(), Some((slot as u32, 0)));
            assert_eq!(job.posted_by(), &station(1));
            assert_eq!(&job.target, &station(1));
        }
        let mut seen = Vec::new();
        for job in boards(JobMixType::Trade, &JobField::default()) {
            match &job.kind {
                JobType::Procure { item, count } => {
                    assert_eq!(
                        items.design(item).category,
                        ItemCategoryType::Raw,
                        "an asteroid cell asks for raw material"
                    );
                    assert_eq!(count % RAW_PROCURE_LOT, 0, "raw material comes by the lot");
                    assert!(
                        (PROCURE_COUNT.0..=PROCURE_COUNT.1).contains(&(count / RAW_PROCURE_LOT))
                    );
                    let goods = items.design(item).traded_price().buy_cr(*count) * 3 / 2;
                    assert_eq!((job.leg_m, job.threat), (0, 0));
                    assert_eq!(u64::from(job.reward.goods_cr), goods);
                    assert!(
                        (FEE_STEP_CR..=FEE_STEPS * FEE_STEP_CR).contains(&job.reward.base_cr)
                            && job.reward.base_cr % FEE_STEP_CR == 0,
                        "a procurement's base is its fee alone: {job:?}"
                    );
                    assert_eq!((job.reward.range_cr, job.reward.threat_cr), (0, 0));
                    seen.push(item.clone());
                }
                JobType::Recover { .. } => {
                    assert!(
                        job.spawns_target(),
                        "an empty field names no wreck: {job:?}"
                    )
                }
                JobType::Neutralize { .. } => {
                    panic!("the trade mix weighs no neutralize: {job:?}")
                }
                JobType::Escort { .. } | JobType::Distress { .. } | JobType::Supply { .. } => {}
            }
        }
        assert!(seen.contains(&"IronOre".into()) && seen.contains(&"StoneOre".into()));
        let derelicts = board(
            10,
            &station(1),
            &[ClusterType::DerelictField],
            &items,
            JobMixType::Trade,
            &JobField::default(),
        );
        for job in &derelicts {
            if let JobType::Procure { item, .. } = &job.kind {
                assert!(
                    matches!(
                        items.design(item).category,
                        ItemCategoryType::Parts | ItemCategoryType::Repair
                    ),
                    "a derelict field asks for parts and plates: {job:?}"
                );
            }
        }
    }

    /// Over a fixed set of 400 seeds every mix posts each kind within five
    /// points of its weight's share, and a kind of weight zero never: with
    /// no field to name and a stocked supply pool, a slot posts the kind it
    /// drew.
    #[test]
    fn each_mix_posts_its_kinds_by_its_weights_and_never_a_kind_of_weight_zero() {
        let items = catalog();
        for mix in JobMixType::ALL {
            let posted: Vec<Job> = (0..400)
                .flat_map(|seed| board(seed, &station(1), &[], &items, mix, &JobField::default()))
                .collect();
            let counts = kind_counts(&posted);
            let weights = mix.weights();
            let total: u32 = weights.iter().sum();
            for (kind, (count, weight)) in
                JobKindType::ALL.into_iter().zip(counts.iter().zip(weights))
            {
                if weight == 0 {
                    assert_eq!(*count, 0, "{mix:?} never posts {kind:?}: {counts:?}");
                    continue;
                }
                let share = *count as f32 / posted.len() as f32;
                let weighed = weight as f32 / total as f32;
                assert!(
                    (share - weighed).abs() < 0.05,
                    "{mix:?} posts {kind:?} on {share:.3} of its slots, weighed {weighed:.3}: \
                     {counts:?}"
                );
            }
        }
        assert_eq!(
            JobMixType::ALL.map(JobMixType::weights),
            [
                [5, 1, 0, 2, 0, 4],
                [1, 6, 1, 2, 1, 1],
                [3, 1, 1, 2, 0, 5],
                [2, 2, 2, 2, 4, 0],
                [2, 0, 4, 1, 3, 2],
                [1, 5, 0, 1, 4, 1],
            ],
            "Mining, Salvage, Trade, Bounty, Patrol, Raid over Procure, Recover, Escort, \
             Distress, Neutralize, Supply"
        );
        assert_eq!(pick_kind([0; 6], 7), None, "no weight, no kind");
        assert_eq!(
            (0..12)
                .map(|pick| pick_kind([0, 2, 0, 0, 1, 0], pick).unwrap())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([JobKindType::Recover, JobKindType::Neutralize]),
            "a pick lands only on a kind with weight"
        );
    }

    /// A recovery and a neutralize name a body of the field while one is
    /// left, once per board, and read its leg and its threat; with none left
    /// they name their own, a drawn leg out.
    #[test]
    fn a_located_kind_names_the_field_once_per_board_and_then_its_own_target() {
        let field = field();
        let items = catalog();
        let (mut own_wrecks, mut own_raiders) = (0, 0);
        // The salvage mix posts every kind and boards of three recoveries;
        // the bounty mix posts boards of three neutralizes.
        let boards = [JobMixType::Salvage, JobMixType::Bounty]
            .into_iter()
            .flat_map(|mix| (0..100).map(move |seed| (mix, seed)));
        for (mix, seed) in boards {
            let posted = board(seed, &station(1), &[], &items, mix, &field);
            let mut named = Vec::new();
            for job in &posted {
                job.validate().unwrap();
                own_wrecks += u32::from(job.spawns_target() && job.threat == 0);
                own_raiders += u32::from(job.spawns_target() && job.threat > 0);
                match &job.kind {
                    JobType::Recover {
                        wreck,
                        wreck_name,
                        item,
                        count,
                    } if job.spawns_target() => {
                        assert_eq!(
                            named
                                .iter()
                                .filter(|body| field.wrecks.iter().any(|w| w.id == **body))
                                .count(),
                            field.wrecks.len(),
                            "a recovery names its own wreck only with the field's all named"
                        );
                        assert_eq!(
                            wreck.to_string(),
                            format!(
                                "sector_1_0_0_cluster_0_0_0_station_job_{}_0_wreck_0",
                                job.id.slot_posting().unwrap().0
                            )
                        );
                        assert_eq!(wreck_name, "Vell derelict");
                        assert!(own_hold(&job.id).contains(&(item.clone(), *count)));
                        assert!(
                            drawn_leg(job.leg_m, JOB_LEG_M) && job.threat == 0,
                            "an own wreck draws its leg: {job:?}"
                        );
                        assert_eq!(
                            u64::from(job.reward.goods_cr),
                            items.design(item).traded_price().buy_cr(*count) / 2
                        );
                        assert_eq!(job.located_body(), Some(wreck));
                        assert_eq!(job.spawned_bodies(), vec![wreck.clone()]);
                        assert!(job.id.possible_bodies().contains(wreck));
                    }
                    JobType::Neutralize { hull, hull_name } if job.spawns_target() => {
                        assert_eq!(
                            named
                                .iter()
                                .filter(|body| field.hostiles.iter().any(|h| h.id == **body))
                                .count(),
                            field.hostiles.len(),
                            "a neutralize names its own raider only with the field's all named"
                        );
                        assert_eq!(*hull, job.id.spawned_body("raider", 0));
                        assert_eq!(hull_name, "Vell raider");
                        assert!(
                            drawn_leg(job.leg_m, NEUTRALIZE_LEG_M),
                            "an own raider draws its leg: {job:?}"
                        );
                        assert_eq!(
                            job.threat,
                            escort_raider_weapons(0.0),
                            "one raider of the poster's band"
                        );
                        assert_eq!(job.reward.threat_cr, JOB_THREAT_CR_PER_WEAPON * job.threat);
                        assert_eq!(job.spawned_bodies(), vec![hull.clone()]);
                        assert!(job.id.possible_bodies().contains(hull));
                    }
                    JobType::Recover {
                        wreck,
                        wreck_name,
                        item,
                        count,
                    } => {
                        let source = field.wrecks.iter().find(|w| w.id == *wreck).unwrap();
                        assert_eq!(wreck_name, &source.name);
                        assert!(source.stacks.contains(&(item.clone(), *count)));
                        assert_eq!(
                            (job.leg_m, job.threat),
                            (source.leg_m, 0),
                            "a recovery's leg is the way to its wreck"
                        );
                        assert_eq!(
                            u64::from(job.reward.goods_cr),
                            items.design(item).traded_price().buy_cr(*count) / 2
                        );
                        assert!(!named.contains(wreck), "a wreck is named once per board");
                        named.push(wreck.clone());
                        assert!(job.located_body() == Some(wreck));
                        assert!(job.spawned_bodies().is_empty());
                        assert_eq!(job.item_ids().count(), 1);
                        assert!(job.title(&items).starts_with("Recover "));
                    }
                    JobType::Neutralize { hull, hull_name } => {
                        let source = field.hostiles.iter().find(|h| h.id == *hull).unwrap();
                        assert_eq!(hull_name, &source.name);
                        assert!(!named.contains(hull), "a hull is named once per board");
                        named.push(hull.clone());
                        assert_eq!(job.title(&items), format!("Neutralize {hull_name}"));
                        assert_eq!(
                            (job.leg_m, job.threat),
                            (source.leg_m, source.weapons),
                            "a neutralize reads its leg and its threat off the hull"
                        );
                        assert_eq!(
                            job.reward.threat_cr,
                            JOB_THREAT_CR_PER_WEAPON * source.weapons
                        );
                    }
                    JobType::Escort {
                        hauler,
                        cargo_cr,
                        raiders,
                    } => {
                        assert_eq!(*raiders, 1, "a poster below 0.25 advancement posts one");
                        assert_eq!(job.spawned_bodies().len() as u32, 1 + raiders);
                        assert_eq!(job.spawned_bodies()[0], *hauler);
                        assert_eq!(
                            hauler.to_string(),
                            format!(
                                "sector_1_0_0_cluster_0_0_0_station_job_{}_0_hauler_0",
                                job.id.slot_posting().unwrap().0
                            )
                        );
                        assert_eq!(job.threat, 1, "one raider with one turret");
                        assert!(
                            drawn_leg(job.leg_m, ESCORT_LEG_M),
                            "an escort draws its leg: {job:?}"
                        );
                        assert_eq!(job.reward.goods_cr, cargo_cr / 4);
                    }
                    JobType::Distress { caller } => {
                        assert_eq!(job.spawned_bodies(), vec![caller.clone()]);
                        assert_eq!(job.title(&items), "Answer a distress call");
                        assert_eq!(job.task(&items), "Dock with the stranded caller.");
                        assert_eq!(job.item_ids().count(), 0);
                        assert!(
                            drawn_leg(job.leg_m, JOB_LEG_M),
                            "a call draws its leg: {job:?}"
                        );
                        assert_eq!(job.threat, 0);
                    }
                    JobType::Supply {
                        caller,
                        item,
                        count,
                    } => {
                        assert_eq!(job.spawned_bodies(), vec![caller.clone()]);
                        assert_eq!(job.located_body(), Some(caller));
                        assert_eq!(job.item_ids().collect::<Vec<_>>(), vec![item]);
                        let goods = items.design(item).traded_price().buy_cr(*count) * 3 / 2;
                        assert_eq!(u64::from(job.reward.goods_cr), goods);
                        assert!(
                            drawn_leg(job.leg_m, JOB_LEG_M),
                            "a supply job draws its leg: {job:?}"
                        );
                    }
                    JobType::Procure { .. } => {}
                }
                assert_eq!(
                    job.reward.range_cr,
                    JOB_RANGE_CR_PER_KM * job.leg_m / 1_000,
                    "at advancement 0 the range pays its plain rate: {job:?}"
                );
            }
        }
        assert!(
            own_wrecks > 0 && own_raiders > 0,
            "the boards posted {own_wrecks} own wreck(s) and {own_raiders} own raider(s)"
        );
    }

    /// The kind a posted job is.
    fn kind_of(job: &Job) -> JobKindType {
        match job.kind {
            JobType::Procure { .. } => JobKindType::Procure,
            JobType::Recover { .. } => JobKindType::Recover,
            JobType::Escort { .. } => JobKindType::Escort,
            JobType::Distress { .. } => JobKindType::Distress,
            JobType::Neutralize { .. } => JobKindType::Neutralize,
            JobType::Supply { .. } => JobKindType::Supply,
        }
    }

    /// With nothing standing in the field every slot of every mix posts the
    /// kind it drew: a recovery and a neutralize name their own target, and
    /// the accept of one asks for no standing body.
    #[test]
    fn a_recover_or_a_neutralize_draw_posts_as_drawn_with_no_target_in_the_field() {
        let items = catalog();
        let poster = station(1);
        let (mut recoveries, mut neutralizes) = (0, 0);
        for mix in JobMixType::ALL {
            for seed in 0..200 {
                let posted = board(seed, &poster, &[], &items, mix, &JobField::default());
                for (id, job) in first_ids(&poster).iter().zip(&posted) {
                    let drawn = SlotDraw::of(seed, id, mix, 0.0).kind;
                    assert_eq!(kind_of(job), drawn, "{mix:?}, seed {seed}: {job:?}");
                    if !matches!(drawn, JobKindType::Recover | JobKindType::Neutralize) {
                        assert!(!job.spawns_target(), "{job:?}");
                        continue;
                    }
                    recoveries += u32::from(drawn == JobKindType::Recover);
                    neutralizes += u32::from(drawn == JobKindType::Neutralize);
                    assert!(job.spawns_target(), "{job:?}");
                    assert_eq!(
                        plan_job_accept(job, Some(&poster), &Jobs::default(), false, false),
                        Ok(()),
                        "the accept puts the target in the world: {job:?}"
                    );
                }
            }
        }
        assert!(recoveries > 0 && neutralizes > 0);
    }

    /// The first board of `station(1)` on `seed` under `mix`, drawn for a
    /// hull of `fit` over an empty field.
    fn fitted_board(seed: u32, mix: JobMixType, fit: Option<JobHullFit>) -> Vec<Job> {
        station_job_offers(
            seed,
            &first_ids(&station(1)),
            &[],
            0.0,
            &catalog(),
            mix,
            &JobField::default(),
            &spawns(),
            &[],
            fit,
        )
    }

    /// Two own targets of one kind on one board carry one name, so the board
    /// gives each a leg of its own: the rows differ by leg and by range pay,
    /// on a first board and on a slot renewed beside standing offers.
    #[test]
    fn two_own_targets_of_one_kind_on_a_board_never_share_a_leg() {
        let items = catalog();
        let poster = station(1);
        let offers = |seed: u32, ids: &[JobId], standing: &[Job]| {
            station_job_offers(
                seed,
                ids,
                &[],
                0.0,
                &items,
                JobMixType::Bounty,
                &JobField::default(),
                &spawns(),
                standing,
                None,
            )
        };
        let mut pairs = 0;
        for seed in 0..400 {
            let first = offers(seed, &first_ids(&poster), &[]);
            let mut renewed = offers(seed, &[JobId::slot(poster.clone(), 0, 1)], &first[1..]);
            renewed.extend_from_slice(&first[1..]);
            for board in [first, renewed] {
                for (at, job) in board.iter().enumerate() {
                    for other in &board[..at] {
                        if !job.spawns_target()
                            || !other.spawns_target()
                            || kind_of(job) != kind_of(other)
                        {
                            continue;
                        }
                        pairs += 1;
                        assert_ne!(job.leg_m, other.leg_m, "seed {seed}: {job:?} {other:?}");
                        assert_ne!(
                            job.reward.range_cr, other.reward.range_cr,
                            "seed {seed}: {job:?} {other:?}"
                        );
                    }
                }
            }
        }
        assert!(pairs > 100, "the Bounty mix pairs its own raiders: {pairs}");
    }

    /// A board drawn for an unarmed hull with a clamp posts three jobs that
    /// hull can do under every mix: a slot whose draw fits keeps its kind,
    /// and a slot that drew a fight posts a kind of the mix the hull can do,
    /// the same on every draw.
    #[test]
    fn a_board_drawn_for_an_unarmed_hull_posts_three_jobs_it_can_do() {
        let items = catalog();
        let unarmed = JobHullFit {
            hold_capacity_g: 100_000_000,
            has_clamp: true,
            has_weapon: false,
        };
        for mix in JobMixType::ALL {
            let (mut redrawn, mut kinds) = (0, BTreeSet::new());
            for seed in 0..200 {
                let drawn = fitted_board(seed, mix, None);
                let posted = fitted_board(seed, mix, Some(unarmed));
                assert_eq!(posted.len(), JOBS_PER_BOARD as usize);
                assert_eq!(posted, fitted_board(seed, mix, Some(unarmed)));
                for (job, drawn) in posted.iter().zip(&drawn) {
                    job.validate().unwrap();
                    assert_eq!(
                        plan_job_hull_fit(job, &items, unarmed),
                        Ok(()),
                        "{mix:?}, seed {seed}: {job:?}"
                    );
                    assert!(
                        mix.weights()[kind_of(job) as usize] > 0,
                        "{mix:?} posts no {:?}",
                        kind_of(job)
                    );
                    if plan_job_hull_fit(drawn, &items, unarmed).is_ok() {
                        // The item may differ: a slot redrawn before this
                        // one took another item out of the pool.
                        assert_eq!(
                            kind_of(job),
                            kind_of(drawn),
                            "a slot whose draw the hull can do keeps its kind"
                        );
                    } else {
                        redrawn += 1;
                        kinds.insert(kind_of(job));
                    }
                }
            }
            let fights = mix.weights()[JobKindType::Escort as usize]
                + mix.weights()[JobKindType::Neutralize as usize];
            assert_eq!(redrawn > 0, fights > 0, "{mix:?} redrew {redrawn} slot(s)");
            if mix == JobMixType::Bounty {
                assert_eq!(
                    kinds,
                    BTreeSet::from([
                        JobKindType::Procure,
                        JobKindType::Recover,
                        JobKindType::Distress
                    ]),
                    "the bounty mix weighs no supply job, and the second draw reaches every \
                     other kind an unarmed hull can do"
                );
            }
        }
    }

    /// A hull with no clamp, no weapon and a hold of two units is posted
    /// three procurements cut to its hold; a hull with no hold at all can
    /// do no kind, and its board is the plain draw.
    #[test]
    fn a_board_drawn_for_a_bare_hull_cuts_its_procurements_to_the_hold() {
        let items = catalog();
        let bare = JobHullFit {
            hold_capacity_g: 2_000,
            has_clamp: false,
            has_weapon: false,
        };
        for mix in JobMixType::ALL {
            for seed in 0..50 {
                for job in fitted_board(seed, mix, Some(bare)) {
                    assert!(
                        matches!(job.kind, JobType::Procure { count: 2, .. }),
                        "{mix:?}, seed {seed}: {job:?}"
                    );
                    assert_eq!(plan_job_hull_fit(&job, &items, bare), Ok(()));
                }
                assert_eq!(
                    fitted_board(seed, mix, Some(JobHullFit::default())),
                    fitted_board(seed, mix, None),
                    "a hull that can do nothing keeps the draw"
                );
            }
        }
    }

    /// Whether `leg_m` is one of the legs a slot draws from `range`.
    fn drawn_leg(leg_m: u32, range: (u32, u32)) -> bool {
        (range.0..=range.1).contains(&leg_m) && (leg_m - range.0).is_multiple_of(JOB_LEG_STEP_M)
    }

    /// One job of each kind over the test catalog, for the reward rule.
    fn kinds() -> [JobType; 6] {
        let id = JobId::slot(station(1), 0, 0);
        [
            JobType::Procure {
                item: "IronOre".into(),
                count: 5,
            },
            JobType::Recover {
                wreck: body("cluster_1_0_0_hull", 2),
                wreck_name: "Vell derelict".to_string(),
                item: "Frame".into(),
                count: 3,
            },
            JobType::Escort {
                hauler: id.spawned_body("hauler", 0),
                cargo_cr: 1_001,
                raiders: 2,
            },
            JobType::Distress {
                caller: id.spawned_body("caller", 0),
            },
            JobType::Supply {
                caller: id.spawned_body("caller", 0),
                item: "Medkit".into(),
                count: 3,
            },
            JobType::Neutralize {
                hull: body("cluster_1_0_0_hull", 0),
                hull_name: "Kessel armored".to_string(),
            },
        ]
    }

    #[test]
    fn a_job_s_base_is_its_kind_s_base_times_the_advancement_factor_plus_the_fee_once() {
        let items = catalog();
        // Procure, Recover, Escort, Distress, Supply, Neutralize.
        let bases = [0, 100, 200, 200, 200, 300];
        for (advancement, factor) in [(0.0, 1.0), (0.15, 1.3), (0.5, 2.0), (1.0, 3.0)] {
            for (kind, base) in kinds().iter().zip(bases) {
                for fee in [50, 250] {
                    assert_eq!(
                        job_reward(kind, 0, 0, advancement, fee, &items).base_cr,
                        (f64::from(base) * factor).round() as u32 + fee,
                        "{} at advancement {advancement} with a fee of {fee}",
                        kind.name()
                    );
                }
            }
        }
    }

    #[test]
    fn a_job_s_goods_term_is_a_share_of_its_goods_at_ask_whatever_the_advancement() {
        let items = catalog();
        // 5 iron ore at 16; 3 frame spars at 60; 1,001 cr of cargo; 3
        // medkits at 60.
        let goods = [5 * 16 * 3 / 2, 3 * 60 / 2, 1_001 / 4, 0, 3 * 60 * 3 / 2, 0];
        for advancement in [0.0, 0.5, 1.0] {
            for (kind, goods) in kinds().iter().zip(goods) {
                assert_eq!(
                    job_reward(kind, 8_000, 2, advancement, 100, &items).goods_cr,
                    goods,
                    "{} at advancement {advancement}",
                    kind.name()
                );
            }
        }
    }

    #[test]
    fn a_recovery_s_goods_term_stops_at_its_cap() {
        let items = catalog();
        let recover = |count| JobType::Recover {
            wreck: body("cluster_1_0_0_hull", 2),
            wreck_name: "Vell derelict".to_string(),
            item: "Frame".into(),
            count,
        };
        let goods = |count| job_reward(&recover(count), 0, 0, 0.0, 50, &items).goods_cr;
        assert_eq!(goods(66), 66 * 60 / 2, "under the cap half the stack");
        assert_eq!(goods(67), RECOVER_GOODS_CAP_CR);
        assert_eq!(goods(40_000), RECOVER_GOODS_CAP_CR);
    }

    #[test]
    fn a_job_s_range_term_is_30_cr_a_km_times_the_advancement_factor() {
        let items = catalog();
        let [_, _, escort, ..] = kinds();
        let range =
            |leg_m, advancement| job_reward(&escort, leg_m, 0, advancement, 50, &items).range_cr;
        assert_eq!(range(0, 1.0), 0, "no leg, no range pay");
        assert_eq!(range(6_000, 0.0), 180);
        assert_eq!(range(16_000, 0.0), 480);
        assert_eq!(range(10_000, 0.15), 390);
        assert_eq!(range(10_000, 0.5), 600);
        assert_eq!(range(10_000, 1.0), 900);
        assert_eq!(range(4_200, 0.0), 126);
        assert_eq!(range(4_250, 0.0), 128, "a half credit rounds up");
    }

    #[test]
    fn a_job_s_threat_term_is_300_cr_a_weapon_at_every_advancement() {
        let items = catalog();
        let [.., neutralize] = kinds();
        for advancement in [0.0, 0.5, 1.0] {
            let threat =
                |weapons| job_reward(&neutralize, 0, weapons, advancement, 50, &items).threat_cr;
            assert_eq!(threat(0), 0, "an unarmed target pays no threat");
            assert_eq!(threat(1), 300);
            assert_eq!(threat(9), 2_700);
        }
    }

    #[test]
    fn a_reward_s_terms_and_its_total_saturate_at_a_credit_balance() {
        // Eight at a thousand million each ask past a credit balance.
        let costly = GameItems::new([item("Relic", ItemCategoryType::Parts, 1_000_000_000)]);
        let procure = JobType::Procure {
            item: "Relic".into(),
            count: 8,
        };
        let reward = job_reward(&procure, u32::MAX, u32::MAX, 1.0, 250, &costly);
        assert_eq!(
            reward,
            JobReward {
                base_cr: 250,
                goods_cr: u32::MAX,
                // The longest leg a u32 holds, at 90 cr a km: under a
                // credit balance.
                range_cr: 386_547_057,
                threat_cr: u32::MAX,
            }
        );
        assert_eq!(reward.total_cr(), u32::MAX);
        let reward = JobReward {
            base_cr: 250,
            goods_cr: 120,
            range_cr: 300,
            threat_cr: 600,
        };
        assert_eq!(reward.total_cr(), 1_270);
        assert_eq!(
            JobReward::flat(180),
            JobReward {
                base_cr: 180,
                goods_cr: 0,
                range_cr: 0,
                threat_cr: 0,
            },
            "an authored reward is its base alone"
        );
    }

    #[test]
    fn a_slot_draws_an_escort_leg_of_12_to_16_km_and_any_other_of_6_to_16_km_after_every_earlier_draw(
    ) {
        let mut legs = BTreeSet::new();
        let mut escort_legs = BTreeSet::new();
        for seed in 0..200 {
            let id = JobId::slot(station(1), seed % JOBS_PER_BOARD, seed / JOBS_PER_BOARD);
            let draw = SlotDraw::of(seed, &id, JobMixType::Trade, 0.6);
            legs.insert(draw.leg_m(JOB_LEG_M));
            escort_legs.insert(draw.leg_m(ESCORT_LEG_M));
            // The slot's own stream: the leg pick is the seventh and last
            // draw, so a kind's leg range moves none of the six before it.
            let (slot, posting) = id.slot_posting().unwrap();
            let key = Fnv64::new()
                .write(&seed.to_le_bytes())
                .write(b"station_jobs")
                .write(id.poster.to_string().as_bytes())
                .write(&slot.to_le_bytes())
                .write(&posting.to_le_bytes())
                .finish();
            let mut rng = WyRand::from_seed(key.to_le_bytes());
            assert_eq!(draw.kind, JobMixType::Trade.draw(&mut rng));
            assert_eq!(draw.fee, rng.random_range(1..=FEE_STEPS) * FEE_STEP_CR);
            assert_eq!(draw.pick, rng.random_range(0..u32::MAX));
            assert_eq!(
                draw.count,
                rng.random_range(PROCURE_COUNT.0..=PROCURE_COUNT.1)
            );
            assert_eq!(
                draw.cargo_cr,
                rng.random_range(ESCORT_CARGO_CR.0..=ESCORT_CARGO_CR.1)
            );
            assert_eq!(draw.raiders, draw_escort_raiders(0.6, &mut rng));
            assert_eq!(draw.leg_pick, rng.random_range(0..u32::MAX));
        }
        assert_eq!(
            legs,
            BTreeSet::from([6_000, 8_000, 10_000, 12_000, 14_000, 16_000]),
            "a call and a supply job draw every step of their range and no other leg"
        );
        assert_eq!(
            escort_legs,
            BTreeSet::from([12_000, 14_000, 16_000]),
            "an escort draws every step of its range and no shorter leg"
        );
    }

    /// The base-like catalog: real masses, lots and prices.
    fn base_items() -> GameItems {
        crate::test_support::test_items()
    }

    #[test]
    fn a_supply_job_is_framed_by_the_medkit_role_first_then_by_category() {
        let items = base_items();
        let framing = |id: &str| SupplyFramingType::of(items.design(&id.into()));
        assert_eq!(framing("Medkit"), SupplyFramingType::Rescue);
        assert_eq!(
            framing("HullPlate"),
            SupplyFramingType::Repair,
            "a hull plate files under Repair beside the medkit but is no rescue"
        );
        assert_eq!(framing("Rations"), SupplyFramingType::Resupply);
        for ammo in ["PdcRound", "RailSlug", "Torpedo"] {
            assert_eq!(framing(ammo), SupplyFramingType::Rearm);
        }
        assert_eq!(framing("IronOre"), SupplyFramingType::SupplyRun);
        assert_eq!(framing("Panel"), SupplyFramingType::SupplyRun);

        let job = |item: &str, count| Job {
            id: JobId::slot(station(1), 0, 0),
            kind: JobType::Supply {
                caller: JobId::slot(station(1), 0, 0).spawned_body("caller", 0),
                item: item.into(),
                count,
            },
            target: station(1),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(500),
        };
        for (item, count, title, task, verb) in [
            (
                "Medkit",
                3,
                "Rescue a stranded crew with 3 Medkit",
                "Dock with the stranded caller with 3 Medkit in your cargo for its injured \
                 crew.",
                "Rescue",
            ),
            (
                "Rations",
                6,
                "Resupply a stranded ship with 6 Rations",
                "Dock with the stranded caller with 6 Rations in your cargo to feed its crew.",
                "Resupply",
            ),
            (
                "PdcRound",
                400,
                "Rearm a stranded ship with 400 PDC round",
                "Dock with the stranded caller with 400 PDC round in your cargo to refill its \
                 magazines.",
                "Rearm",
            ),
            (
                "HullPlate",
                4,
                "Repair a stranded ship with 4 Hull plate",
                "Dock with the stranded caller with 4 Hull plate in your cargo to patch its \
                 breached hull.",
                "Repair",
            ),
            (
                "WaterIce",
                5,
                "Supply a stranded ship with 5 Water ice",
                "Dock with the stranded caller with 5 Water ice in your cargo to get it under \
                 way.",
                "Supply",
            ),
        ] {
            let job = job(item, count);
            job.validate().unwrap();
            assert_eq!(job.title(&items), title);
            assert_eq!(job.task(&items), task);
            assert_eq!(job.verb(&items), verb);
        }
        assert_eq!(
            job("Medkit", 3).verb(&GameItems::default()),
            "Supply",
            "an item the catalog lacks reads as a plain run"
        );
        assert!(job("Medkit", 0).validate().is_err(), "a zero count");
        let mut stranger = job("Medkit", 3);
        stranger.kind = JobType::Supply {
            caller: JobId::slot(station(1), 1, 0).spawned_body("caller", 0),
            item: "Medkit".into(),
            count: 3,
        };
        assert!(
            stranger.validate().is_err(),
            "another slot's caller is not the job's own"
        );
    }

    #[test]
    fn a_supply_count_comes_in_lots_and_stays_under_the_mass_cap_for_every_pool_item() {
        let items = base_items();
        let pool = supply_pool(&items);
        let ids: Vec<&str> = pool.iter().map(|design| design.id.as_str()).collect();
        for wanted in [
            "Medkit",
            "Rations",
            "PdcRound",
            "RailSlug",
            "Torpedo",
            "HullPlate",
        ] {
            assert!(ids.contains(&wanted), "{wanted} is in the pool: {ids:?}");
        }
        for unwanted in ["UnmarkedCores", "SalvagedParts", "Frame", "Composite"] {
            assert!(
                !ids.contains(&unwanted),
                "{unwanted} is contraband or dear salvage: {ids:?}"
            );
        }
        for design in &pool {
            for drawn in PROCURE_COUNT.0..=PROCURE_COUNT.1 {
                let count = supply_count(design, drawn);
                assert!(count > 0);
                assert!(
                    design.stack_mass_g(count) <= u64::from(SUPPLY_MASS_CAP_G),
                    "{count} {} outweigh the cap",
                    design.id
                );
            }
        }
        let count = |id: &str, drawn| supply_count(items.design(&id.into()), drawn);
        assert_eq!(count("PdcRound", 5), 500, "PDC rounds come by the lot");
        assert_eq!(count("Torpedo", 8), 1, "one torpedo weighs 150 kg");
        assert_eq!(count("RailSlug", 8), 8);
        assert_eq!(count("Medkit", 3), 3);
    }

    #[test]
    fn a_supply_posting_draws_a_framing_then_an_item_and_keeps_the_drawn_leg() {
        let items = base_items();
        let pool = supply_pool(&items);
        let id = JobId::slot(station(1), 0, 0);
        let rescue = SlotDraw {
            kind: JobKindType::Supply,
            fee: 100,
            pick: 0,
            count: 3,
            cargo_cr: 300,
            raiders: 1,
            // The fourth step of a supply job's range: 12 km.
            leg_pick: 3,
            redraw: 0,
        };
        let posting = supply_posting(&id, rescue, &pool);
        assert_eq!(
            posting,
            Posting {
                kind: JobType::Supply {
                    caller: id.spawned_body("caller", 0),
                    item: "Medkit".into(),
                    count: 3,
                },
                leg_m: 12_000,
                threat: 0,
            },
            "pick 0 draws the first framing, a rescue: three medkits"
        );
        assert_eq!(
            posting.job(id, rescue.fee, 0.0, &items).reward,
            JobReward {
                base_cr: 200 + 100,
                goods_cr: 270,
                range_cr: 360,
                threat_cr: 0,
            },
            "the base and the fee once, three medkits at 60 cr plus half, 12 km"
        );
    }

    #[test]
    fn a_supply_dock_takes_the_whole_stack_or_nothing() {
        let items = base_items();
        let medkit = ItemDesignId::from(ItemRoleType::Medkit);
        let hold = |stacks: &[(&str, u32)]| {
            ShipInventory::new(
                &items,
                1_000_000,
                stacks.iter().map(|(id, count)| ((*id).into(), *count)),
            )
        };
        assert_eq!(plan_job_supply(&hold(&[("Medkit", 3)]), &medkit, 3), Ok(()));
        assert_eq!(plan_job_supply(&hold(&[("Medkit", 5)]), &medkit, 3), Ok(()));
        assert_eq!(
            plan_job_supply(&hold(&[("Medkit", 1)]), &medkit, 3),
            Err(SupplyRefusalType::ShortItems {
                item: medkit.clone(),
                need: 3,
                have: 1
            }),
            "a short hold delivers nothing"
        );
        assert_eq!(
            plan_job_supply(&hold(&[("HullPlate", 4), ("Rations", 9)]), &medkit, 3),
            Err(SupplyRefusalType::ShortItems {
                item: medkit,
                need: 3,
                have: 0
            }),
            "no other item stands in for the asked one"
        );
    }

    #[test]
    fn each_advancement_band_draws_a_raider_count_inside_its_row() {
        let rows: [(&[f32], u32, u32); 4] = [
            (&[0.0, 0.1, 0.249], 1, 1),
            (&[0.25, 0.4, 0.499], 1, 2),
            (&[0.5, 0.6, 0.749], 2, 3),
            (&[0.75, 0.9, 1.0], 3, 3),
        ];
        for (advancements, least, most) in rows {
            for advancement in advancements {
                let drawn: BTreeSet<u32> = (0..64_u64)
                    .map(|seed| {
                        let mut rng = WyRand::from_seed(seed.to_le_bytes());
                        draw_escort_raiders(*advancement, &mut rng)
                    })
                    .collect();
                assert_eq!(
                    drawn,
                    (least..=most).collect(),
                    "advancement {advancement} draws every count of its row and no other"
                );
            }
        }
    }

    #[test]
    fn an_escort_s_threat_is_its_raiders_times_the_weapons_of_its_band() {
        let id = JobId::slot(station(1), 0, 0);
        let draw = |raiders| SlotDraw {
            kind: JobKindType::Escort,
            fee: 50,
            pick: 0,
            count: 2,
            cargo_cr: 1_000,
            raiders,
            // The first step of an escort's range.
            leg_pick: 0,
            redraw: 0,
        };
        // Each band's budget turrets, then the last band's scavenger slots.
        for (advancement, weapons) in [(0.0, 1), (0.2, 1), (0.25, 2), (0.5, 3), (0.75, 3), (1.0, 4)]
        {
            assert_eq!(escort_raider_weapons(advancement), weapons);
            for raiders in 1..=ESCORT_RAIDERS_MAX {
                let posting = escort_posting(&id, draw(raiders), advancement);
                assert_eq!(
                    (posting.leg_m, posting.threat),
                    (ESCORT_LEG_M.0, raiders * weapons),
                    "{raiders} raider(s) at advancement {advancement}"
                );
            }
        }
        assert_eq!(
            ShipSizeType::Advancement.weapon_slots(ShipRoleType::Scavenger, 1.0),
            ShipRoleType::Scavenger.weapon_slots(1.0),
            "the last band's raider is the civilization's own scavenger"
        );
    }

    /// A board whose clusters want no catalog item draws from every item a
    /// market deals in, and a supply job from its own pool: neither ever
    /// asks for a research pack, which no market sells.
    #[test]
    fn a_job_fallback_never_picks_a_research_pack() {
        let pack = ItemDesign {
            market: ItemMarketType::CraftOnly,
            ..item("ResearchPack", ItemCategoryType::Research, 0)
        };
        let items = GameItems::new([
            pack,
            item("Rations", ItemCategoryType::Food, 8),
            item("Medkit", ItemCategoryType::Repair, 60),
            item("PdcRound", ItemCategoryType::Ammo, 4),
        ]);
        assert!(supply_pool(&items)
            .iter()
            .all(|design| design.id.as_str() != "ResearchPack"));
        // The two mixes that post procurements and supply jobs.
        for mix in [JobMixType::Mining, JobMixType::Trade] {
            for seed in 0..50 {
                let posted = board(
                    seed,
                    &station(1),
                    &[ClusterType::RockOnly],
                    &items,
                    mix,
                    &JobField::default(),
                );
                assert!(
                    posted
                        .iter()
                        .flat_map(Job::item_ids)
                        .all(|item| item.as_str() != "ResearchPack"),
                    "a {mix:?} board on seed {seed} asks for a research pack"
                );
            }
        }
    }

    #[test]
    fn a_small_pool_repeats_an_item_and_an_empty_catalog_is_a_fault() {
        let medkit = || item("Medkit", ItemCategoryType::Repair, 60);
        let only_food = GameItems::new([item("Rations", ItemCategoryType::Food, 8), medkit()]);
        let posted = board(
            3,
            &station(1),
            &[ClusterType::PlanetHeavy],
            &only_food,
            JobMixType::Trade,
            &JobField::default(),
        );
        assert_eq!(posted.len(), JOBS_PER_BOARD as usize);
        assert!(posted.iter().all(|job| match &job.kind {
            JobType::Procure { item, .. } => item.as_str() == "Rations",
            _ => true,
        }));
        let ammo_only = GameItems::new([item("PdcRound", ItemCategoryType::Ammo, 4), medkit()]);
        let posted = board(
            3,
            &station(1),
            &[ClusterType::RockOnly],
            &ammo_only,
            JobMixType::Trade,
            &JobField::default(),
        );
        assert_eq!(
            posted.len(),
            JOBS_PER_BOARD as usize,
            "no wanted item draws from every item"
        );
        let empty = std::panic::catch_unwind(|| {
            board(
                3,
                &station(1),
                &[],
                &GameItems::default(),
                JobMixType::Trade,
                &JobField::default(),
            )
        });
        assert!(empty.is_err(), "an empty catalog has nothing to post");
    }

    /// No board asks for contraband: not in a cell with no cluster, not
    /// when no wanted item is left and the pool falls back to the catalog,
    /// and never for a supply job, whatever the mix.
    #[test]
    fn a_board_never_procures_or_supplies_contraband() {
        let contraband = item("UnmarkedCores", ItemCategoryType::Contraband, 300);
        let whole = GameItems::new(catalog().iter().cloned().chain([contraband.clone()]));
        // PdcRound and Medkit are not Raw, so a rock-only board falls back.
        let fallback = GameItems::new([
            item("PdcRound", ItemCategoryType::Ammo, 4),
            item("Medkit", ItemCategoryType::Repair, 60),
            contraband,
        ]);
        let only_contraband =
            GameItems::new([item("UnmarkedCores", ItemCategoryType::Contraband, 300)]);
        assert!(
            supply_pool(&only_contraband).is_empty(),
            "contraband never stands in a supply pool"
        );
        let mut supplies = 0;
        for (items, clusters) in [
            (&whole, &[][..]),
            (&whole, &ClusterType::ALL[..]),
            (&fallback, &[ClusterType::RockOnly][..]),
        ] {
            for mix in [JobMixType::Trade, JobMixType::Patrol] {
                for seed in 0..40 {
                    for job in board(
                        seed,
                        &station(1),
                        clusters,
                        items,
                        mix,
                        &JobField::default(),
                    ) {
                        if let JobType::Procure { item, .. } | JobType::Supply { item, .. } =
                            &job.kind
                        {
                            supplies += usize::from(matches!(job.kind, JobType::Supply { .. }));
                            assert_ne!(
                                items.design(item).category,
                                ItemCategoryType::Contraband,
                                "seed {seed}: {job:?}"
                            );
                        }
                    }
                }
            }
        }
        assert!(supplies > 0, "the boards drew supply jobs to check");
    }

    /// The first procurement a trade board posts on seed 10.
    fn a_procurement() -> (GameItems, GeneratedBodyId, Job) {
        let items = catalog();
        let poster = station(1);
        let job = (0..100)
            .flat_map(|seed| {
                board(
                    seed,
                    &poster,
                    &[ClusterType::AsteroidRich],
                    &items,
                    JobMixType::Trade,
                    &JobField::default(),
                )
            })
            .find(|job| job.kind.is_procurement())
            .expect("a trade board posts a procurement");
        (items, poster, job)
    }

    #[test]
    fn accept_and_hand_in_move_a_procurement_through_held_to_completed_and_refuse_in_order() {
        let (items, poster, job) = a_procurement();
        let JobType::Procure { item, count } = job.kind.clone() else {
            unreachable!()
        };
        let reward_cr = job.reward.total_cr();
        let mut jobs = Jobs::default();

        assert_eq!(
            plan_job_accept(&job, None, &jobs, false, true),
            Err(JobAcceptRefusalType::NotDocked)
        );
        assert_eq!(
            plan_job_accept(&job, Some(&station(2)), &jobs, false, true),
            Err(JobAcceptRefusalType::NotPostedHere)
        );
        plan_job_accept(&job, Some(&poster), &jobs, false, false)
            .expect("a procurement reads no target");
        jobs.accept(job.clone());
        assert_eq!(jobs.held(), std::slice::from_ref(&job));
        assert_eq!(
            plan_job_accept(&job, Some(&poster), &jobs, false, true),
            Err(JobAcceptRefusalType::AlreadyHeld)
        );

        let mut hold = ShipInventory::new(&items, 1_000_000, []);
        let none = Jobs::default();
        let here = JobHandInPartner {
            id: poster.clone(),
            credits_cr: 10_000,
        };
        assert_eq!(
            plan_job_hand_in(&job, None, &hold, 100, &none),
            Err(JobHandInRefusalType::NotDocked)
        );
        assert_eq!(
            plan_job_hand_in(
                &job,
                Some(&JobHandInPartner {
                    id: station(2),
                    credits_cr: 10_000
                }),
                &hold,
                100,
                &none
            ),
            Err(JobHandInRefusalType::WrongStation {
                needed: poster.clone()
            })
        );
        assert_eq!(
            plan_job_hand_in(&job, Some(&here), &hold, 100, &none),
            Err(JobHandInRefusalType::ShortItems {
                item: item.clone(),
                need: count,
                have: 0
            })
        );
        hold.add(&items, &item, count);
        assert_eq!(
            plan_job_hand_in(
                &job,
                Some(&JobHandInPartner {
                    id: poster.clone(),
                    credits_cr: reward_cr - 1
                }),
                &hold,
                100,
                &none
            ),
            Err(JobHandInRefusalType::StationCannotPay {
                need: reward_cr,
                have: reward_cr - 1
            })
        );
        assert_eq!(
            plan_job_hand_in(&job, Some(&here), &hold, u32::MAX, &none),
            Err(JobHandInRefusalType::CreditOverflow)
        );
        let plan = plan_job_hand_in(&job, Some(&here), &hold, 100, &none).unwrap();
        assert_eq!(
            plan,
            JobHandInPlan {
                goods: Some((item.clone(), count)),
                reward_cr,
                own_cr: 100 + reward_cr,
                station_cr: 10_000 - reward_cr,
            }
        );
        let done = jobs.complete(&job.id);
        assert_eq!(done, job);
        assert!(jobs.held().is_empty());
        assert_eq!(jobs.completed(), std::slice::from_ref(&job));
        assert_eq!(
            plan_job_accept(&job, Some(&poster), &jobs, false, true),
            Err(JobAcceptRefusalType::AlreadyDone)
        );
        jobs.validate().unwrap();
    }

    /// An offer refresh checks current, held, expired, docked and the fee in
    /// that order, moving the fee from the player to the station only once
    /// every check passes.
    #[test]
    fn an_offer_refresh_checks_current_held_expired_docked_and_the_fee_in_order() {
        let poster = station(1);
        let elsewhere = station(2);
        let id = JobId::slot(poster.clone(), 0, 0);
        assert_eq!(
            plan_job_offer_refresh(&id, false, false, false, Some(&poster), 1_000, 1_000),
            Err(JobOfferRefreshRefusalType::Stale)
        );
        assert_eq!(
            plan_job_offer_refresh(&id, true, true, false, Some(&poster), 1_000, 1_000),
            Err(JobOfferRefreshRefusalType::Held)
        );
        assert_eq!(
            plan_job_offer_refresh(&id, true, false, true, Some(&poster), 1_000, 1_000),
            Err(JobOfferRefreshRefusalType::Expired)
        );
        assert_eq!(
            plan_job_offer_refresh(&id, true, false, false, None, 1_000, 1_000),
            Err(JobOfferRefreshRefusalType::NotDocked)
        );
        assert_eq!(
            plan_job_offer_refresh(&id, true, false, false, Some(&elsewhere), 1_000, 1_000),
            Err(JobOfferRefreshRefusalType::NotDocked)
        );
        assert_eq!(
            plan_job_offer_refresh(&id, true, false, false, Some(&poster), 99, 1_000),
            Err(JobOfferRefreshRefusalType::CreditsShort {
                need: 100,
                have: 99
            })
        );
        assert_eq!(
            plan_job_offer_refresh(&id, true, false, false, Some(&poster), 1_000, u32::MAX),
            Err(JobOfferRefreshRefusalType::CreditOverflow)
        );
        assert_eq!(
            plan_job_offer_refresh(&id, true, false, false, Some(&poster), 1_000, 1_000),
            Ok(JobOfferRefreshPlan {
                fee_cr: JOB_OFFER_REFRESH_FEE_CR,
                own_cr: 900,
                station_cr: 1_100,
            })
        );
    }

    /// An allowed refresh plan does not itself touch the slot: the caller
    /// still asks [`JobPostings::request_paid_refresh`] to mark it, which
    /// `post` carries into the next posting the same as an unpaid renewal.
    #[test]
    fn an_allowed_refresh_plan_marks_the_slot_only_once_the_caller_asks() {
        let items = catalog();
        let poster = station(1);
        let field = field();
        let before = board(10, &poster, &[], &items, JobMixType::Raid, &field);
        let mut postings = JobPostings::default();
        postings.post(before.clone(), 0.0);
        let id = before[0].id.clone();

        let plan = plan_job_offer_refresh(&id, true, false, false, Some(&poster), 1_000, 1_000)
            .expect("a current, unheld, unexpired offer docked at its station refreshes");
        assert_eq!(
            plan,
            JobOfferRefreshPlan {
                fee_cr: JOB_OFFER_REFRESH_FEE_CR,
                own_cr: 900,
                station_cr: 1_100,
            }
        );
        assert!(
            !postings.slot(&id).unwrap().paid_refresh_requested,
            "planning a refresh does not itself mark the slot"
        );

        postings.request_paid_refresh(&id);
        assert!(postings.slot(&id).unwrap().paid_refresh_requested);
        let renewed = id.next_posting();
        let drawn = station_job_offers(
            10,
            std::slice::from_ref(&renewed),
            &[],
            0.0,
            &items,
            JobMixType::Raid,
            &field,
            &spawns(),
            &before[1..],
            None,
        );
        postings.post(drawn, 10.0);
        assert!(
            !postings.slot(&renewed).unwrap().paid_refresh_requested,
            "a renewal resets the mark"
        );
    }

    #[test]
    fn a_located_job_refuses_the_accept_of_a_gone_target_and_the_hand_in_until_done() {
        let items = catalog();
        let poster = station(1);
        let field = field();
        let located: Vec<Job> = (0..100)
            .flat_map(|seed| board(seed, &poster, &[], &items, JobMixType::Salvage, &field))
            .filter(|job| !job.kind.is_procurement())
            .collect();
        let recover = located
            .iter()
            .find(|job| matches!(job.kind, JobType::Recover { .. }) && !job.spawns_target())
            .unwrap()
            .clone();
        let neutralize = located
            .iter()
            .find(|job| matches!(job.kind, JobType::Neutralize { .. }) && !job.spawns_target())
            .unwrap()
            .clone();
        let escort = located
            .iter()
            .find(|job| matches!(job.kind, JobType::Escort { .. }) && job.id != recover.id)
            .unwrap()
            .clone();
        let mut jobs = Jobs::default();
        for job in [&recover, &neutralize] {
            assert_eq!(
                plan_job_accept(job, Some(&poster), &jobs, false, false),
                Err(JobAcceptRefusalType::TargetGone),
                "{job:?}"
            );
            plan_job_accept(job, Some(&poster), &jobs, false, true).unwrap();
        }
        plan_job_accept(&escort, Some(&poster), &jobs, false, false)
            .expect("an escort reads no target: its hauler spawns on the accept");
        jobs.accept(recover.clone());
        jobs.accept(escort.clone());
        // The open world lays the leg when the accept spawns the hauler.
        jobs.lay_leg(&escort.id, Meters3::default());

        let here = JobHandInPartner {
            id: poster.clone(),
            credits_cr: 10_000,
        };
        let empty = ShipInventory::new(&items, 1_000_000, []);
        assert_eq!(
            plan_job_hand_in(&escort, Some(&here), &empty, 100, &jobs),
            Err(JobHandInRefusalType::NotDone),
            "an escort hands in once its leg is over"
        );

        // The stack taken off the wreck and aboard: the recovery is ready,
        // with no mark.
        let JobType::Recover { item, count, .. } = &recover.kind else {
            unreachable!()
        };
        let hold = ShipInventory::new(&items, 1_000_000, [(item.clone(), *count)]);
        jobs.count_wreck_transfer(&recover.id, ItemTransferType::Take, *count);
        assert!(jobs.is_ready(&recover, Some(&hold)));
        assert!(!jobs.is_done(&recover.id), "nothing marks a recovery");
        jobs.validate().unwrap();
        let plan = plan_job_hand_in(&recover, Some(&here), &hold, 100, &jobs).unwrap();
        assert_eq!(plan.goods, None, "a recovery takes nothing at the hand-in");
        assert_eq!(plan.own_cr, 100 + recover.reward.total_cr());
        jobs.complete(&recover.id);
        assert!(
            !jobs.is_ready(&recover, Some(&hold)),
            "a completed job is no longer ready"
        );
        assert_eq!(jobs.completed(), std::slice::from_ref(&recover));

        let dropped = jobs.drop(&escort.id);
        assert_eq!(dropped, escort);
        assert!(jobs.held().is_empty());
        assert!(!jobs.is_completed(&escort.id));
        assert!(jobs.is_dropped(&escort.id), "a dropped job is recorded");
        assert!(
            !jobs.is_dropped(&recover.id),
            "a completed job is not dropped"
        );
        assert_eq!(
            plan_job_accept(&escort, Some(&poster), &jobs, false, false),
            Err(JobAcceptRefusalType::Expired),
            "a dropped job's posting is retired"
        );
        jobs.validate().unwrap();
        jobs.clear();
        assert!(!jobs.is_dropped(&escort.id), "a clear forgets the drops");
    }

    #[test]
    fn validate_refuses_a_dropped_job_held_or_completed() {
        let (_, _, job) = a_procurement();
        let mut held = Jobs::default();
        held.held.push(job.clone());
        held.dropped.insert(job.id.clone());
        assert!(held.validate().unwrap_err().contains("list it dropped"));
        let mut completed = Jobs::default();
        completed.completed.push(job.clone());
        completed.dropped.insert(job.id.clone());
        assert!(completed
            .validate()
            .unwrap_err()
            .contains("completed and dropped"));
    }

    #[test]
    fn validate_refuses_a_job_held_twice_held_and_completed_or_done_but_not_held() {
        let (_, poster, job) = a_procurement();
        let mut twice = Jobs::default();
        twice.held.push(job.clone());
        twice.held.push(job.clone());
        assert!(twice.validate().unwrap_err().contains("twice"));
        let mut both = Jobs::default();
        both.held.push(job.clone());
        both.completed.push(job.clone());
        assert!(both.validate().unwrap_err().contains("completed"));
        let mut loose = Jobs::default();
        loose.done.push(job.id.clone());
        assert!(loose.validate().unwrap_err().contains("not held"));
        let mut zero = job.clone();
        zero.reward = JobReward::flat(0);
        assert!(zero.validate().unwrap_err().contains("pays nothing"));
        let mut elsewhere = job.clone();
        elsewhere.target = station(2);
        assert!(elsewhere.validate().unwrap_err().contains("poster"));
        let mut foreign = Job {
            id: JobId::slot(poster.clone(), 1, 0),
            kind: JobType::Escort {
                hauler: body("other_hauler", 0),
                cargo_cr: 500,
                raiders: 1,
            },
            target: poster,
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(300),
        };
        assert!(foreign.validate().unwrap_err().contains("not its own"));
        foreign.kind = JobType::Escort {
            hauler: foreign.id.spawned_body("hauler", 0),
            cargo_cr: 0,
            raiders: 1,
        };
        assert!(foreign.validate().unwrap_err().contains("carries nothing"));
        for raiders in [0, ESCORT_RAIDERS_MAX + 1] {
            foreign.kind = JobType::Escort {
                hauler: foreign.id.spawned_body("hauler", 0),
                cargo_cr: 500,
                raiders,
            };
            assert!(foreign.validate().unwrap_err().contains("raider(s)"));
        }
    }

    #[test]
    fn validate_refuses_a_leg_no_undone_escort_holds_and_an_undone_escort_without_a_leg() {
        let (_, poster, procurement) = a_procurement();
        let id = JobId::slot(poster.clone(), 1, 0);
        let escort = Job {
            kind: JobType::Escort {
                hauler: id.spawned_body("hauler", 0),
                cargo_cr: 500,
                raiders: 1,
            },
            id,
            target: poster,
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(300),
        };
        escort.validate().unwrap();
        let mark = Meters3(Vec3::new(0.0, 0.0, -10_000.0));

        let mut bare = Jobs::default();
        bare.accept(escort.clone());
        assert!(bare.validate().unwrap_err().contains("no leg"));

        let mut laid = bare.clone();
        laid.lay_leg(&escort.id, mark);
        laid.validate().unwrap();
        laid.start_leg(&escort.id);
        laid.validate().unwrap();

        let mut done = laid.clone();
        done.mark_done(&escort.id);
        assert_eq!(done.legs().count(), 0, "a done escort's leg is over");
        done.validate().unwrap();
        let mut stale = done.clone();
        stale.legs.insert(
            escort.id.clone(),
            EscortLeg {
                mark,
                started: true,
            },
        );
        assert!(stale
            .validate()
            .unwrap_err()
            .contains("no held, undone escort"));

        let mut dropped = laid.clone();
        dropped.drop(&escort.id);
        assert_eq!(dropped.legs().count(), 0, "a dropped escort's leg is over");
        let mut loose = Jobs::default();
        loose.accept(procurement.clone());
        loose.legs.insert(
            procurement.id.clone(),
            EscortLeg {
                mark,
                started: false,
            },
        );
        assert!(loose
            .validate()
            .unwrap_err()
            .contains("no held, undone escort"));
    }

    /// A renewed slot posts under the next posting, a different offer whose
    /// body ids differ from every earlier posting's, beside the board's
    /// standing offers, which keep their slots and their bodies.
    #[test]
    fn a_renewed_slot_posts_a_new_offer_under_a_new_id_beside_the_standing_offers() {
        let items = catalog();
        let poster = station(1);
        let field = field();
        let before = board(10, &poster, &[], &items, JobMixType::Raid, &field);
        let mut postings = JobPostings::default();
        postings.post(before.clone(), 0.0);
        let first: Vec<(u32, f64, &Job)> = postings
            .board(&poster)
            .unwrap()
            .iter()
            .map(|slot| (slot.posting, slot.posted_at, &slot.offer))
            .collect();
        assert_eq!(
            first,
            before
                .iter()
                .map(|offer| (0, 0.0, offer))
                .collect::<Vec<_>>()
        );
        let renewed = JobId::slot(poster.clone(), 0, 1);
        let standing = before[1..].to_vec();
        let drawn = station_job_offers(
            10,
            std::slice::from_ref(&renewed),
            &[],
            0.0,
            &items,
            JobMixType::Raid,
            &field,
            &spawns(),
            &standing,
            None,
        );
        assert_eq!(drawn.len(), 1);
        assert_eq!(drawn[0].id, renewed);
        assert_ne!(
            (drawn[0].kind.clone(), drawn[0].reward),
            (before[0].kind.clone(), before[0].reward),
            "a renewed slot draws afresh"
        );
        drawn[0].validate().unwrap();
        for job in &standing {
            if let Some(body) = job.located_body() {
                assert_ne!(
                    drawn[0].located_body(),
                    Some(body),
                    "the new offer names no body a standing offer names"
                );
            }
        }
        postings.post(drawn.clone(), 30.0);
        assert_eq!(
            postings.slot(&renewed),
            Some(&SlotPosting {
                posting: 1,
                posted_at: 30.0,
                offer: drawn[0].clone(),
                paid_refresh_requested: false,
            })
        );
        assert_eq!(
            postings.slot(&before[0].id),
            None,
            "the old posting is off the slot"
        );
        for job in &standing {
            assert_eq!(
                postings.slot(&job.id).map(|slot| &slot.offer),
                Some(job),
                "a standing slot keeps its offer"
            );
        }
        let old_bodies = before[0].id.possible_bodies();
        for body in renewed.possible_bodies() {
            assert!(
                !old_bodies.contains(&body),
                "a new posting mints no body id of the old one: {body}"
            );
        }
        assert_eq!(
            renewed.possible_bodies()[0].to_string(),
            "sector_1_0_0_cluster_0_0_0_station_job_0_1_hauler_0"
        );
        assert_eq!(renewed.to_string(), format!("{poster}#0.1"));
        postings.validate(30.0).unwrap();
    }

    /// A paid refresh marks the posted slot, which `post` carries unchanged
    /// into its next posting if the caller does not renew it first and
    /// resets to `false` once the slot does renew, so the mark never
    /// outlives the posting it was asked for.
    #[test]
    fn a_paid_refresh_marks_its_slot_and_post_resets_it_on_renewal() {
        let items = catalog();
        let poster = station(1);
        let field = field();
        let before = board(10, &poster, &[], &items, JobMixType::Raid, &field);
        let mut postings = JobPostings::default();
        postings.post(before.clone(), 0.0);
        let id = before[0].id.clone();
        assert!(!postings.slot(&id).unwrap().paid_refresh_requested);
        postings.request_paid_refresh(&id);
        assert!(
            postings.slot(&id).unwrap().paid_refresh_requested,
            "the request marks the slot's current posting"
        );
        let renewed = id.next_posting();
        let drawn = station_job_offers(
            10,
            std::slice::from_ref(&renewed),
            &[],
            0.0,
            &items,
            JobMixType::Raid,
            &field,
            &spawns(),
            &before[1..],
            None,
        );
        postings.post(drawn, 10.0);
        assert!(
            !postings.slot(&renewed).unwrap().paid_refresh_requested,
            "a renewal resets the mark"
        );
    }

    #[test]
    #[should_panic(expected = "off the board")]
    fn a_paid_refresh_of_an_unknown_slot_panics() {
        let poster = station(1);
        let mut postings = JobPostings::default();
        postings.post(
            board(10, &poster, &[], &catalog(), JobMixType::Raid, &field()),
            0.0,
        );
        postings.request_paid_refresh(&JobId::slot(poster, JOBS_PER_BOARD, 0));
    }

    #[test]
    #[should_panic(expected = "the slot is on posting")]
    fn a_paid_refresh_off_its_slot_s_posting_panics() {
        let poster = station(1);
        let mut postings = JobPostings::default();
        postings.post(
            board(10, &poster, &[], &catalog(), JobMixType::Raid, &field()),
            0.0,
        );
        postings.request_paid_refresh(&JobId::slot(poster, 0, 1));
    }

    /// A posted offer is the record: a dropped recovery whose wreck is gone
    /// stays on its slot as it was posted, refused at the accept, while
    /// another slot renews over the changed field; at its own expiry the
    /// slot renews and the new offer names the wreck no more.
    #[test]
    fn a_standing_offer_keeps_its_job_until_its_slot_renews_whatever_the_field_does() {
        let items = catalog();
        let poster = station(1);
        let field = field();
        let (before, k) = (0..200)
            .find_map(|seed| {
                let posted = board(seed, &poster, &[], &items, JobMixType::Salvage, &field);
                let k = posted
                    .iter()
                    .position(|job| matches!(job.kind, JobType::Recover { .. }))?;
                Some((posted, k))
            })
            .expect("a salvage board posts a recovery");
        let recovery = before[k].clone();
        let wreck = recovery.located_body().unwrap().clone();
        let mut postings = JobPostings::default();
        postings.post(before.clone(), 0.0);
        let mut jobs = Jobs::default();
        jobs.accept(recovery.clone());
        assert_eq!(jobs.drop(&recovery.id), recovery);

        let mut gone = field.clone();
        gone.wrecks.retain(|candidate| candidate.id != wreck);
        let other = (k + 1) % JOBS_PER_BOARD as usize;
        let next = before[other].id.next_posting();
        let standing: Vec<Job> = before
            .iter()
            .filter(|job| job.id != before[other].id)
            .cloned()
            .collect();
        let drawn = station_job_offers(
            7,
            std::slice::from_ref(&next),
            &[],
            0.0,
            &items,
            JobMixType::Salvage,
            &gone,
            &spawns(),
            &standing,
            None,
        );
        postings.post(drawn, 30.0);
        for job in &standing {
            assert_eq!(
                postings.slot(&job.id).map(|slot| &slot.offer),
                Some(job),
                "a slot that did not renew keeps its offer over a changed field"
            );
        }
        assert_eq!(
            plan_job_accept(&recovery, Some(&poster), &jobs, false, false),
            Err(JobAcceptRefusalType::Expired),
            "the dropped recovery's posting is retired"
        );

        let renewed = recovery.id.next_posting();
        let standing: Vec<Job> = postings
            .board(&poster)
            .unwrap()
            .iter()
            .map(|slot| slot.offer.clone())
            .filter(|job| job.id != recovery.id)
            .collect();
        let drawn = station_job_offers(
            7,
            std::slice::from_ref(&renewed),
            &[],
            0.0,
            &items,
            JobMixType::Salvage,
            &gone,
            &spawns(),
            &standing,
            None,
        );
        assert_ne!(drawn[0].located_body(), Some(&wreck));
        postings.post(drawn, 120.0);
        assert!(postings.slot(&recovery.id).is_none());
        postings.validate(120.0).unwrap();
    }

    /// A new offer leaves out what each held job is about and every body it
    /// put in the world, and what each unexpired offer on every board names;
    /// an expired or handed-in offer frees its body, and a board left with
    /// no candidate names targets of its own.
    #[test]
    fn no_new_offer_names_a_body_a_held_job_or_an_unexpired_offer_names() {
        let items = catalog();
        let rule = JobOfferRule {
            offer_seconds: 100.0,
            escort_offer_seconds: 300.0,
        };
        let a = station(1);
        let b = station(2);
        let raider = |job: &Job| job.raider_ids();
        let escort = (0..200)
            .flat_map(|seed| board(seed, &station(3), &[], &items, JobMixType::Trade, &field()))
            .find(|job| matches!(job.kind, JobType::Escort { .. }))
            .expect("a trade board posts an escort");
        let mut field = field();
        for id in raider(&escort) {
            field.hostiles.push(JobHull {
                name: id.to_string(),
                id,
                leg_m: 7_500,
                weapons: 1,
            });
        }
        let posted_a = board(4, &a, &[], &items, JobMixType::Salvage, &field);
        let mut postings = JobPostings::default();
        postings.post(posted_a.clone(), 0.0);
        let mut jobs = Jobs::default();
        jobs.accept(escort.clone());

        let named = postings.named_bodies(rule, 50.0, &jobs);
        for body in escort.spawned_bodies() {
            assert!(named.contains(&body), "a held job's body is named: {body}");
        }
        for body in posted_a.iter().filter_map(Job::located_body) {
            assert!(
                named.contains(body),
                "an unexpired offer's body is named: {body}"
            );
        }
        let mut open = field.clone();
        open.wrecks.retain(|wreck| !named.contains(&wreck.id));
        open.hostiles.retain(|hull| !named.contains(&hull.id));
        for seed in 0..60 {
            for job in board(seed, &b, &[], &items, JobMixType::Salvage, &open) {
                if let Some(body) = job.located_body() {
                    assert!(!named.contains(body), "'{}' names '{body}' again", job.id);
                }
            }
        }

        let none = JobField::default();
        let mut own = 0;
        for seed in 0..20 {
            for job in board(seed, &b, &[], &items, JobMixType::Raid, &none) {
                job.validate().unwrap();
                if matches!(
                    job.kind,
                    JobType::Recover { .. } | JobType::Neutralize { .. }
                ) {
                    assert!(
                        job.spawns_target(),
                        "a board with no candidate names its own target: {:?}",
                        job.kind
                    );
                    own += 1;
                }
            }
        }
        assert!(own > 0, "a raid board with no field posts its own targets");

        let expired = postings.named_bodies(rule, 300.0, &Jobs::default());
        assert!(
            expired.is_empty(),
            "an expired offer, an escort's included, frees its body"
        );
        if let Some(offer) = posted_a.iter().find(|job| job.located_body().is_some()) {
            let mut handed = Jobs::default();
            handed.accept(offer.clone());
            handed.complete(&offer.id);
            assert!(
                !postings
                    .named_bodies(rule, 50.0, &handed)
                    .contains(offer.located_body().unwrap()),
                "a handed-in offer frees its body"
            );
            let mut dropped = Jobs::default();
            dropped.accept(offer.clone());
            dropped.drop(&offer.id);
            assert!(
                !postings
                    .named_bodies(rule, 50.0, &dropped)
                    .contains(offer.located_body().unwrap()),
                "a dropped offer frees its body for the renewed slot"
            );
        }
    }

    /// An offer expires exactly at its stamp plus the window; an accept of an
    /// expired offer is refused before the target check.
    #[test]
    fn an_offer_expires_at_its_stamp_plus_the_window_and_the_accept_refuses_it() {
        let (_, poster, job) = a_procurement();
        let rule = JobOfferRule {
            offer_seconds: 100.0,
            escort_offer_seconds: 300.0,
        };
        let slot = SlotPosting {
            posting: 0,
            posted_at: 50.0,
            offer: job.clone(),
            paid_refresh_requested: false,
        };
        assert_eq!(slot.remaining(rule, 60.0), 90.0);
        let noisy = SlotPosting {
            posted_at: 40.081_234_5 + 1_201.0,
            ..slot.clone()
        };
        assert_eq!(
            noisy.remaining(
                JobOfferRule {
                    offer_seconds: 1_200.0,
                    escort_offer_seconds: 3_600.0,
                },
                noisy.posted_at
            ),
            1_200.0,
            "a read on the posting frame has the whole window, with no residue"
        );
        assert!(!slot.is_expired(rule, 149.9));
        assert!(slot.is_expired(rule, 150.0));
        assert!(slot.is_expired(rule, 200.0));
        let escort_slot = SlotPosting {
            offer: Job {
                kind: JobType::Escort {
                    hauler: job.id.spawned_body("hauler", 0),
                    cargo_cr: 600,
                    raiders: 1,
                },
                ..job.clone()
            },
            ..slot.clone()
        };
        assert_eq!(escort_slot.remaining(rule, 50.0), 300.0);
        assert!(!escort_slot.is_expired(rule, 150.0));
        assert!(escort_slot.is_expired(rule, 350.0));

        let jobs = Jobs::default();
        assert_eq!(
            plan_job_accept(&job, Some(&poster), &jobs, true, false),
            Err(JobAcceptRefusalType::Expired),
            "an expired offer is refused before its target is read"
        );
        plan_job_accept(&job, Some(&poster), &jobs, false, true).unwrap();

        assert_eq!(offer_deadline_text(1_200.0), "expires in 20 min");
        assert_eq!(
            offer_deadline_text(1_200.0 + 1e-12),
            "expires in 20 min",
            "float residue on a whole minute does not add a minute"
        );
        assert_eq!(offer_deadline_text(60.0), "expires in 1 min");
        assert_eq!(offer_deadline_text(61.0), "expires in 2 min");
        assert_eq!(offer_deadline_text(59.5), "expires in 60 s");
        assert_eq!(offer_deadline_text(0.4), "expires in 1 s");
        assert_eq!(offer_deadline_text(0.0), "expired");
        assert_eq!(offer_deadline_text(-5.0), "expired");
    }

    /// The postings refuse a record no session wrote: a stamp ahead of the
    /// clock, a board of the wrong width, an offer off its slot's posting or
    /// one no board could post; and a post of any other shape than a whole
    /// first board or a slot's next posting is a fault.
    #[test]
    fn postings_validate_refuses_an_offer_off_its_slot_and_a_stamp_ahead_of_the_clock() {
        let items = catalog();
        let poster = station(1);
        let first = board(10, &poster, &[], &items, JobMixType::Trade, &field());
        let mut postings = JobPostings::default();
        postings.post(first.clone(), 10.0);
        postings.validate(10.0).unwrap();
        assert!(
            postings.validate(9.0).unwrap_err().contains("clock reads"),
            "a stamp ahead of the clock is refused"
        );
        let mut moved = postings.clone();
        moved.boards.get_mut(&poster).unwrap()[0].offer = first[1].clone();
        assert!(
            moved.validate(10.0).unwrap_err().contains("on slot 0"),
            "an offer off its slot is refused"
        );
        let mut unpaid = postings.clone();
        unpaid.boards.get_mut(&poster).unwrap()[0].offer.reward = JobReward::flat(0);
        assert!(
            unpaid.validate(10.0).unwrap_err().contains("pays nothing"),
            "an offer no board could post is refused"
        );
        let mut narrow = postings.clone();
        narrow.boards.get_mut(&poster).unwrap().pop();
        assert!(
            narrow.validate(10.0).unwrap_err().contains("slot(s)"),
            "a board of the wrong width is refused"
        );
        let again = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            postings.clone().post(first.clone(), 20.0);
        }));
        assert!(
            again.is_err(),
            "posting a slot's current posting again panics"
        );
        let partial = std::panic::catch_unwind(|| {
            JobPostings::default().post(first[..1].to_vec(), 20.0);
        });
        assert!(partial.is_err(), "opening a board with one slot panics");
        let nothing = std::panic::catch_unwind(|| JobPostings::default().post(Vec::new(), 20.0));
        assert!(nothing.is_err(), "posting nothing panics");
        assert!(JobPostings::default().is_empty());
        postings.clear();
        assert!(postings.is_empty());
    }

    #[test]
    fn the_hull_gate_refuses_each_kind_the_hull_cannot_do_and_passes_a_fit_hull() {
        let items = catalog();
        let poster = station(0);
        let id = |slot| JobId::slot(poster.clone(), slot, 0);
        let job = |slot, kind| Job {
            id: id(slot),
            kind,
            target: poster.clone(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100),
        };
        let procure = job(
            0,
            JobType::Procure {
                item: "IronOre".into(),
                count: 4,
            },
        );
        let recover = job(
            1,
            JobType::Recover {
                wreck: body("wreck", 0),
                wreck_name: "Vell derelict".into(),
                item: "Frame".into(),
                count: 2,
            },
        );
        let escort = job(
            2,
            JobType::Escort {
                hauler: id(2).spawned_body("hauler", 0),
                cargo_cr: 600,
                raiders: 1,
            },
        );
        let distress = job(
            0,
            JobType::Distress {
                caller: id(0).spawned_body("caller", 0),
            },
        );
        let neutralize = job(
            1,
            JobType::Neutralize {
                hull: body("hull", 0),
                hull_name: "Harrow".into(),
            },
        );
        let supply = job(
            2,
            JobType::Supply {
                caller: id(2).spawned_body("caller", 0),
                item: "Medkit".into(),
                count: 4,
            },
        );
        let bare = JobHullFit {
            hold_capacity_g: 3_999,
            has_clamp: false,
            has_weapon: false,
        };
        assert_eq!(
            plan_job_hull_fit(&procure, &items, bare),
            Err(JobHullRefusalType::HoldTooSmall {
                need_g: 4_000,
                have_g: 3_999
            }),
            "four 1 kg units outweigh a 3,999 g hold"
        );
        assert_eq!(
            plan_job_hull_fit(&recover, &items, bare),
            Err(JobHullRefusalType::NoClamp)
        );
        assert_eq!(
            plan_job_hull_fit(&distress, &items, bare),
            Err(JobHullRefusalType::NoClamp)
        );
        assert_eq!(
            plan_job_hull_fit(&supply, &items, bare),
            Err(JobHullRefusalType::HoldTooSmall {
                need_g: 4_000,
                have_g: 3_999
            }),
            "a supply job's stack must fit the hold first"
        );
        assert_eq!(
            plan_job_hull_fit(
                &supply,
                &items,
                JobHullFit {
                    hold_capacity_g: 4_000,
                    ..bare
                }
            ),
            Err(JobHullRefusalType::NoClamp),
            "and the hull must dock with the caller"
        );
        assert_eq!(
            plan_job_hull_fit(&escort, &items, bare),
            Err(JobHullRefusalType::NoWeapon)
        );
        assert_eq!(
            plan_job_hull_fit(&neutralize, &items, bare),
            Err(JobHullRefusalType::NoWeapon)
        );
        let fit = JobHullFit {
            hold_capacity_g: 4_000,
            has_clamp: true,
            has_weapon: true,
        };
        for job in [&procure, &recover, &escort, &distress, &neutralize, &supply] {
            assert_eq!(
                plan_job_hull_fit(job, &items, fit),
                Ok(()),
                "a hull with the hold, a clamp and a weapon does '{}'",
                job.id
            );
        }
        let armed_only = JobHullFit {
            hold_capacity_g: 4_000,
            has_clamp: false,
            has_weapon: true,
        };
        assert_eq!(plan_job_hull_fit(&escort, &items, armed_only), Ok(()));
        assert_eq!(
            plan_job_hull_fit(&recover, &items, armed_only),
            Err(JobHullRefusalType::NoClamp),
            "a weapon does not stand in for a clamp"
        );
        assert_eq!(
            plan_job_hull_fit(
                &recover,
                &items,
                JobHullFit {
                    hold_capacity_g: 1_999,
                    ..fit
                }
            ),
            Err(JobHullRefusalType::HoldTooSmall {
                need_g: 2_000,
                have_g: 1_999
            }),
            "a recovery is done with its whole stack aboard, so a clamp alone does not fit it"
        );
    }

    #[test]
    fn a_held_job_measures_the_stack_in_the_hold_and_a_located_job_by_done() {
        let poster = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        let id = JobId::slot(poster.clone(), 0, 0);
        let procure = Job {
            id: id.clone(),
            kind: JobType::Procure {
                item: "IronOre".into(),
                count: 4,
            },
            target: poster.clone(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100),
        };
        let items = GameItems::new([ItemDesign {
            id: "IronOre".into(),
            name: "Iron ore".into(),
            about: String::new(),
            category: ItemCategoryType::Raw,
            mass_g: 1_000,
            market: ItemMarketType::Traded {
                lot: 1,
                ask_cr: 16,
                bid_cr: 12,
            },
        }]);
        let hold = ShipInventory::new(&items, 10_000, [("IronOre".into(), 6)]);
        let mut jobs = Jobs::default();
        assert_eq!(
            jobs.progress(&procure, Some(&hold)),
            (4, 4),
            "a hold past the stack reads full, never over"
        );
        assert_eq!(jobs.progress(&procure, None), (0, 4));
        let escort = Job {
            id,
            kind: JobType::Escort {
                hauler: GeneratedBodyId::new(
                    SectorCoord::ORIGIN,
                    "cluster_0_0_0_station_job_0_0_hauler",
                    0,
                ),
                cargo_cr: 600,
                raiders: 1,
            },
            target: poster,
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100),
        };
        jobs.accept(escort.clone());
        assert_eq!(jobs.progress(&escort, Some(&hold)), (0, 1));
        jobs.mark_done(&escort.id);
        assert_eq!(jobs.progress(&escort, Some(&hold)), (1, 1));
    }

    /// A held procurement is ready for the hand-in while the hold carries
    /// its stack, and not once the hold falls short; nothing marks it, and
    /// the mark is refused.
    #[test]
    fn a_procurement_is_ready_while_the_hold_carries_its_stack() {
        let poster = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        let ore: ItemDesignId = "IronOre".into();
        let procure = Job {
            id: JobId::slot(poster.clone(), 0, 0),
            kind: JobType::Procure {
                item: ore.clone(),
                count: 4,
            },
            target: poster,
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100),
        };
        let items = GameItems::new([ItemDesign {
            id: ore.clone(),
            name: "Iron ore".into(),
            about: String::new(),
            category: ItemCategoryType::Raw,
            mass_g: 1_000,
            market: ItemMarketType::Traded {
                lot: 1,
                ask_cr: 16,
                bid_cr: 12,
            },
        }]);
        let hold = |count: u32| ShipInventory::new(&items, 10_000, [(ore.clone(), count)]);
        let mut jobs = Jobs::default();
        assert!(
            !jobs.is_ready(&procure, Some(&hold(4))),
            "an offer is never ready"
        );
        jobs.accept(procure.clone());
        assert!(!jobs.is_ready(&procure, Some(&hold(3))));
        assert!(jobs.is_ready(&procure, Some(&hold(4))));
        assert!(jobs.is_ready(&procure, Some(&hold(6))));
        assert!(
            !jobs.is_ready(&procure, Some(&hold(3))),
            "a unit sold makes it not ready again"
        );
        assert!(!jobs.is_ready(&procure, None), "no hold carries nothing");
        let mark = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            jobs.clone().mark_done(&procure.id);
        }));
        assert!(mark.is_err(), "a procurement is never marked done");
    }

    /// A recovery counts only the units taken off its own wreck while held:
    /// plates aboard before the accept or bought later count none, a Give
    /// back to the wreck takes its units off, and it is ready for the
    /// hand-in while the taken units are still aboard, `min(taken, held)`,
    /// docked with the wreck or not; not ready again once some leave.
    #[test]
    fn a_recovery_counts_only_the_units_taken_off_its_wreck_and_still_aboard() {
        let poster = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        let id = JobId::slot(poster.clone(), 0, 0);
        let plate: ItemDesignId = "HullPlate".into();
        let recover = Job {
            id: id.clone(),
            kind: JobType::Recover {
                wreck: id.spawned_body("wreck", 0),
                wreck_name: "Vell derelict".into(),
                item: plate.clone(),
                count: 3,
            },
            target: poster.clone(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100),
        };
        let items = GameItems::new([ItemDesign {
            id: plate.clone(),
            name: "Hull plate".into(),
            about: String::new(),
            category: ItemCategoryType::Repair,
            mass_g: 1_000,
            market: ItemMarketType::Traded {
                lot: 1,
                ask_cr: 16,
                bid_cr: 12,
            },
        }]);
        let here = JobHandInPartner {
            id: poster,
            credits_cr: 10_000,
        };
        let hold = |count: u32| ShipInventory::new(&items, 100_000, [(plate.clone(), count)]);
        let mut jobs = Jobs::default();
        assert_eq!(
            jobs.progress(&recover, Some(&hold(3))),
            (0, 3),
            "an offer counts none of the plates already aboard"
        );
        jobs.accept(recover.clone());
        assert_eq!(
            jobs.progress(&recover, Some(&hold(3))),
            (0, 3),
            "the accept counts none of the plates already aboard"
        );
        assert_eq!(
            plan_job_hand_in(&recover, Some(&here), &hold(3), 100, &jobs),
            Err(JobHandInRefusalType::ShortItems {
                item: plate.clone(),
                need: 3,
                have: 0,
            })
        );

        jobs.count_wreck_transfer(&recover.id, ItemTransferType::Take, 1);
        assert_eq!(jobs.taken(&recover.id), 1);
        assert_eq!(jobs.progress(&recover, Some(&hold(4))), (1, 3));
        assert!(!jobs.is_ready(&recover, Some(&hold(4))));
        jobs.count_wreck_transfer(&recover.id, ItemTransferType::Take, 2);
        assert_eq!(jobs.progress(&recover, Some(&hold(6))), (3, 3));
        assert!(
            jobs.is_ready(&recover, Some(&hold(6))),
            "the stack taken and aboard is the whole work"
        );
        assert!(!jobs.is_done(&recover.id), "nothing marks it");
        jobs.validate().unwrap();
        assert_eq!(
            plan_job_hand_in(&recover, Some(&here), &hold(2), 100, &jobs),
            Err(JobHandInRefusalType::ShortItems {
                item: plate.clone(),
                need: 3,
                have: 2,
            }),
            "taken plates sold or jettisoned before the hand-in count no more"
        );
        assert_eq!(jobs.progress(&recover, Some(&hold(2))), (2, 3));
        assert!(
            !jobs.is_ready(&recover, Some(&hold(2))),
            "a taken plate that left the hold makes it not ready again"
        );
        assert!(jobs.is_ready(&recover, Some(&hold(3))));
        let plan = plan_job_hand_in(&recover, Some(&here), &hold(3), 100, &jobs).unwrap();
        assert_eq!(plan.goods, None, "a recovery takes nothing at the hand-in");

        jobs.count_wreck_transfer(&recover.id, ItemTransferType::Give, 2);
        assert_eq!(
            jobs.progress(&recover, Some(&hold(6))),
            (1, 3),
            "a Give back to the wreck takes its units off"
        );
        jobs.count_wreck_transfer(&recover.id, ItemTransferType::Give, 5);
        assert_eq!(jobs.taken(&recover.id), 0, "down to none, never below");
        jobs.validate().unwrap();
        jobs.count_wreck_transfer(&recover.id, ItemTransferType::Take, 3);
        jobs.complete(&recover.id);
        assert_eq!(jobs.taken(&recover.id), 0, "the hand-in ends the count");
        jobs.validate().unwrap();
    }

    /// A visit job: the `index`th job of `ship`'s first visit to `station`,
    /// a procurement of iron ore.
    fn visit_job(station: &GeneratedBodyId, ship: &GeneratedBodyId, index: u32) -> Job {
        Job {
            id: JobId {
                poster: station.clone(),
                source: JobSourceType::Visit {
                    visit: crate::station_visits::prelude::StationVisitId {
                        ship: ship.clone(),
                        ordinal: 0,
                    },
                    index,
                },
            },
            kind: JobType::Procure {
                item: "IronOre".into(),
                count: 2,
            },
            target: station.clone(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(40),
        }
    }

    /// A visitor's jobs stand beside the slots under their own ids. An
    /// accepted one outlives the window renewal and its own deadline; an
    /// open one goes at the first window renewal of its station after its
    /// posting or at its own [`VISIT_EXTRA_OFFER_SECONDS`], whichever comes
    /// first; a completed
    /// one leaves the board without taking the others with it.
    #[test]
    fn an_accepted_visit_job_outlives_renewal_and_deadline_while_an_open_one_does_not() {
        let station = station(1);
        let ship = body("cluster_1_0_0_hull", 0);
        let [held, open, done, late] = [0, 1, 2, 3].map(|index| visit_job(&station, &ship, index));
        assert_eq!(
            held.id.to_string(),
            format!("{station}#{ship}_visit_0.0"),
            "a visit job is named by its station, its visit and its index"
        );
        assert_eq!(held.id.slot_posting(), None, "a visit job holds no slot");
        held.validate().unwrap();

        let mut postings = JobPostings::default();
        let mut jobs = Jobs::default();
        for job in [&held, &open, &done] {
            postings.post_visit(job.clone(), 100.0);
        }
        assert_eq!(postings.open_visit_postings(&station, &jobs), 3);
        jobs.accept(held.clone());
        jobs.accept(done.clone());
        assert_eq!(
            postings.open_visit_postings(&station, &jobs),
            1,
            "a held job is no open posting"
        );
        jobs.complete(&done.id);
        assert_eq!(
            postings.expire_visit_postings(&jobs, 200.0),
            vec![done.id.clone()],
            "a completed job leaves the board and the others stand"
        );

        // The window renewal takes the open one and keeps the held one.
        assert_eq!(postings.retire_visit_postings(&station, &jobs, 200.0), 1);
        assert!(postings.visit_posting(&open.id).is_none());
        assert!(postings.visit_posting(&held.id).is_some());

        // A later visitor's open job dies at its own deadline; the held one
        // stands past it.
        postings.post_visit(late.clone(), 300.0);
        assert_eq!(
            postings.retire_visit_postings(&station, &jobs, 300.0),
            0,
            "a visitor that docks on the renewal frame keeps its posting"
        );
        let deadline = 300.0 + VISIT_EXTRA_OFFER_SECONDS;
        assert!(postings
            .expire_visit_postings(&jobs, deadline - 1.0)
            .is_empty());
        assert_eq!(
            postings.remaining(
                &late.id,
                JobOfferRule {
                    offer_seconds: 60.0,
                    escort_offer_seconds: 60.0,
                },
                deadline - 1.0
            ),
            Some(1.0)
        );
        assert_eq!(
            postings.expire_visit_postings(&jobs, deadline),
            vec![late.id.clone()]
        );
        assert!(postings.visit_posting(&held.id).is_some());
        assert!(postings
            .expire_visit_postings(&jobs, deadline * 10.0)
            .is_empty());
        postings.validate(deadline * 10.0).unwrap();
    }

    /// The job a scenario posted on `station` under `key`: a procurement of
    /// iron ore.
    fn scenario_job(station: &GeneratedBodyId, key: &str) -> Job {
        Job {
            id: JobId::scenario(station.clone(), key),
            kind: JobType::Procure {
                item: "IronOre".into(),
                count: 2,
            },
            target: station.clone(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(40),
        }
    }

    /// A scenario's job stands beside the slots under its key with no
    /// window. An open one and a held one stand whatever the clock reads; a
    /// handed-in one and a dropped one come off the board.
    #[test]
    fn a_scenario_posting_stands_until_the_player_hands_it_in_or_drops_it() {
        let station = station(1);
        let rule = JobOfferRule {
            offer_seconds: 60.0,
            escort_offer_seconds: 60.0,
        };
        let [open, held, done, dropped] =
            ["open", "held", "done", "dropped"].map(|key| scenario_job(&station, key));
        assert_eq!(
            open.id.to_string(),
            format!("{station}#open"),
            "a scenario job is named by its station and its key"
        );
        assert_eq!(open.id.slot_posting(), None, "a scenario job holds no slot");
        assert_eq!(open.id.post_key(), Some("open"));
        assert!(open.id.possible_bodies().is_empty());

        let mut postings = JobPostings::default();
        let mut jobs = Jobs::default();
        for job in [&open, &held, &done, &dropped] {
            postings.post_scenario(job.clone(), 100.0);
        }
        for job in [&held, &done, &dropped] {
            jobs.accept(job.clone());
        }
        jobs.complete(&done.id);
        jobs.drop(&dropped.id);

        let far = 1.0e9;
        assert!(postings.offers(&open.id, rule, far), "no window passes");
        assert_eq!(postings.remaining(&open.id, rule, far), None);
        assert_eq!(
            postings.retire_scenario_postings(&jobs),
            vec![done.id.clone(), dropped.id.clone()]
        );
        assert!(postings.offers(&open.id, rule, far));
        assert!(postings.scenario_posting(&held.id).is_some());
        assert!(!postings.offers(&done.id, rule, far));
        assert!(postings.retire_scenario_postings(&jobs).is_empty());
        assert_eq!(postings.item_ids().count(), 2);
        postings.validate(far).unwrap();
        jobs.validate().unwrap();

        jobs.complete(&held.id);
        jobs.accept(open.clone());
        jobs.drop(&open.id);
        postings.retire_scenario_postings(&jobs);
        assert!(
            postings.is_empty(),
            "the last posting takes its station out"
        );
    }

    #[test]
    fn a_scenario_job_is_a_procurement_under_a_key_that_never_reads_as_another_id() {
        let station = station(1);
        for key in ["a", "walk", "ore_run_2"] {
            assert!(is_job_post_key(key), "{key}");
            scenario_job(&station, key).validate().unwrap();
        }
        for key in ["", "2nd", "_x", "Walk", "ore run", "a.b", "a#b", "0.1"] {
            assert!(!is_job_post_key(key), "{key}");
            let refusal = scenario_job(&station, key).validate().unwrap_err();
            assert!(refusal.contains("is posted under the key"), "{refusal}");
        }

        let mut escort = scenario_job(&station, "walk");
        escort.kind = JobType::Escort {
            hauler: body("cluster_1_0_0_station_job_0_0_hauler", 0),
            cargo_cr: 600,
            raiders: 1,
        };
        let refusal = escort.validate().unwrap_err();
        assert!(refusal.contains("not a procurement"), "{refusal}");
    }

    #[test]
    fn postings_validate_refuses_a_scenario_job_off_its_station_twice_or_ahead_of_the_clock() {
        let other = station(2);
        let station = station(1);
        let job = scenario_job(&station, "walk");

        let mut ahead = JobPostings::default();
        ahead.post_scenario(job.clone(), 100.0);
        ahead.validate(100.0).unwrap();
        let refusal = ahead.validate(99.0).unwrap_err();
        assert!(refusal.contains("is stamped at 100 s of play"), "{refusal}");

        let posting = ScenarioPosting {
            posted_at: 0.0,
            offer: job.clone(),
        };
        let mut twice = JobPostings::default();
        twice
            .scenario
            .insert(station.clone(), vec![posting.clone(), posting.clone()]);
        let refusal = twice.validate(0.0).unwrap_err();
        assert!(refusal.ends_with("twice"), "{refusal}");

        let mut elsewhere = JobPostings::default();
        elsewhere.scenario.insert(other, vec![posting]);
        let refusal = elsewhere.validate(0.0).unwrap_err();
        assert!(refusal.contains("no scenario job of it"), "{refusal}");
    }

    fn caller_hull() -> GeneratedBodyId {
        body("encounter_7_caller", 0)
    }

    fn hail_distress(serial: u32) -> Job {
        let caller = caller_hull();
        Job {
            id: JobId::hail(caller.clone(), serial),
            kind: JobType::Distress {
                caller: caller.clone(),
            },
            target: caller,
            leg_m: 8_000,
            threat: 0,
            reward: JobReward::flat(600),
        }
    }

    fn hail_supply(serial: u32) -> Job {
        let mut job = hail_distress(serial);
        job.kind = JobType::Supply {
            caller: caller_hull(),
            item: "Rations".into(),
            count: 4,
        };
        job
    }

    const FULL_FIT: JobHullFit = JobHullFit {
        hold_capacity_g: 1_000_000,
        has_clamp: true,
        has_weapon: true,
    };

    #[test]
    fn a_hail_job_id_never_reads_as_a_slot_a_visit_or_a_scenario_id() {
        let caller = caller_hull();
        let id = JobId::hail(caller.clone(), 7);
        assert_eq!(id.to_string(), format!("{caller}#hail.7"));
        let source = id.to_string();
        let source = source.split_once('#').unwrap().1;
        assert!(!is_job_post_key(source), "no scenario key holds a '.'");
        assert!(
            !source.starts_with(|first: char| first.is_ascii_digit()),
            "a slot id opens with its slot number"
        );
        assert!(
            !source.contains("_visit_"),
            "a visit id holds its ship and '_visit_'"
        );
        assert!(id.is_hail());
        assert_eq!(id.slot_posting(), None);
        assert_eq!(id.post_key(), None);
        assert!(id.possible_bodies().is_empty());
        assert!(!JobId::slot(caller, 0, 7).is_hail());
    }

    #[test]
    fn a_hail_job_is_a_distress_call_or_a_supply_job_about_its_poster() {
        let distress = hail_distress(0);
        let supply = hail_supply(1);
        distress.validate().unwrap();
        supply.validate().unwrap();
        for job in [&distress, &supply] {
            assert_eq!(job.posted_by(), &caller_hull());
            assert_eq!(job.located_body(), Some(&caller_hull()));
            assert!(
                job.spawned_bodies().is_empty(),
                "the caller hailed before the accept: the accept puts no body in the world"
            );
        }

        let mut procure = hail_distress(2);
        procure.kind = JobType::Procure {
            item: "IronOre".into(),
            count: 2,
        };
        let mut neutralize = hail_distress(3);
        neutralize.kind = JobType::Neutralize {
            hull: caller_hull(),
            hull_name: "Kessel armored".to_string(),
        };
        let mut escort = hail_distress(4);
        escort.kind = JobType::Escort {
            hauler: caller_hull(),
            cargo_cr: 600,
            raiders: 1,
        };
        let mut recover = hail_distress(5);
        recover.kind = JobType::Recover {
            wreck: caller_hull(),
            wreck_name: "Vell derelict".to_string(),
            item: "IronOre".into(),
            count: 2,
        };
        for job in [procure, neutralize, escort, recover] {
            let refusal = job.validate().unwrap_err();
            assert!(
                refusal.contains("not a distress call or a supply job"),
                "{refusal}"
            );
        }

        let mut elsewhere = hail_distress(6);
        elsewhere.target = station(1);
        let refusal = elsewhere.validate().unwrap_err();
        assert!(refusal.contains("not at its poster"), "{refusal}");

        let other = body("encounter_8_caller", 0);
        let mut other_caller = hail_distress(7);
        other_caller.kind = JobType::Distress {
            caller: other.clone(),
        };
        let refusal = other_caller.validate().unwrap_err();
        assert!(refusal.contains("names the caller"), "{refusal}");
        let mut other_supply = hail_supply(8);
        other_supply.kind = JobType::Supply {
            caller: other,
            item: "Rations".into(),
            count: 4,
        };
        let refusal = other_supply.validate().unwrap_err();
        assert!(refusal.contains("names the caller"), "{refusal}");

        let mut held = Jobs::default();
        held.accept(distress.clone());
        held.mark_done(&distress.id);
        held.validate().unwrap();
        assert_eq!(
            held.marked_body(&distress, None),
            Some(&caller_hull()),
            "a done hail job still points at its caller"
        );
    }

    #[test]
    fn no_board_lists_a_hail_job() {
        let job = hail_distress(0);
        let rule = JobOfferRule {
            offer_seconds: 60.0,
            escort_offer_seconds: 60.0,
        };
        let mut postings = JobPostings::default();
        assert!(!postings.offers(&job.id, rule, 0.0));
        assert_eq!(postings.remaining(&job.id, rule, 0.0), None);

        postings.visits.insert(
            caller_hull(),
            vec![VisitPosting {
                posted_at: 0.0,
                offer: job,
            }],
        );
        let refusal = postings.validate(0.0).unwrap_err();
        assert!(refusal.contains("no visit job of it"), "{refusal}");
    }

    #[test]
    fn a_hail_offer_is_accepted_undocked_and_refused_by_every_other_accept_rule() {
        let items = catalog();
        let job = hail_supply(0);
        let mut jobs = Jobs::default();

        plan_job_accept(&job, None, &jobs, false, false)
            .expect("a hail job reads no dock and no standing target");
        plan_job_accept(&job, Some(&station(1)), &jobs, false, false)
            .expect("a station dock does not gate a hail job");
        plan_hail_accept(&job, &jobs, false, &items, FULL_FIT).unwrap();

        assert_eq!(
            plan_hail_accept(&job, &jobs, true, &items, FULL_FIT),
            Err(HailAcceptRefusalType::Accept(JobAcceptRefusalType::Expired))
        );
        let no_clamp = JobHullFit {
            has_clamp: false,
            ..FULL_FIT
        };
        assert_eq!(
            plan_hail_accept(&job, &jobs, false, &items, no_clamp),
            Err(HailAcceptRefusalType::Hull(JobHullRefusalType::NoClamp))
        );
        assert_eq!(
            plan_hail_accept(&hail_distress(1), &jobs, false, &items, no_clamp),
            Err(HailAcceptRefusalType::Hull(JobHullRefusalType::NoClamp))
        );
        let small_hold = JobHullFit {
            hold_capacity_g: 3_999,
            ..FULL_FIT
        };
        assert_eq!(
            plan_hail_accept(&job, &jobs, false, &items, small_hold),
            Err(HailAcceptRefusalType::Hull(
                JobHullRefusalType::HoldTooSmall {
                    need_g: 4_000,
                    have_g: 3_999,
                }
            ))
        );
        assert_eq!(
            plan_hail_accept(&job, &jobs, true, &items, no_clamp),
            Err(HailAcceptRefusalType::Accept(JobAcceptRefusalType::Expired)),
            "the accept rules are read before the hull"
        );

        jobs.accept(job.clone());
        assert_eq!(
            plan_hail_accept(&job, &jobs, false, &items, FULL_FIT),
            Err(HailAcceptRefusalType::Accept(
                JobAcceptRefusalType::AlreadyHeld
            ))
        );
        jobs.mark_done(&job.id);
        jobs.complete(&job.id);
        assert_eq!(
            plan_hail_accept(&job, &jobs, false, &items, FULL_FIT),
            Err(HailAcceptRefusalType::Accept(
                JobAcceptRefusalType::AlreadyDone
            ))
        );
        let declined = hail_distress(2);
        jobs.accept(declined.clone());
        jobs.drop(&declined.id);
        assert_eq!(
            plan_hail_accept(&declined, &jobs, false, &items, FULL_FIT),
            Err(HailAcceptRefusalType::Accept(JobAcceptRefusalType::Expired))
        );

        let poster = station(1);
        let board_job = scenario_job(&poster, "walk");
        assert_eq!(
            plan_hail_accept(&board_job, &Jobs::default(), false, &items, FULL_FIT),
            Err(HailAcceptRefusalType::Accept(
                JobAcceptRefusalType::NotDocked
            )),
            "a station job is accepted at its station"
        );
    }

    #[test]
    fn a_done_hail_job_pays_the_player_alone_and_refuses_an_overflow() {
        let items = catalog();
        let job = hail_distress(0);
        let reward = job.reward.total_cr();

        assert_eq!(
            plan_hail_pay(&job, 100, false),
            Err(JobHandInRefusalType::NotDone)
        );
        assert_eq!(
            plan_hail_pay(&job, 100, true),
            Ok(HailPayPlan {
                reward_cr: reward,
                own_cr: 100 + reward,
            })
        );
        assert_eq!(
            plan_hail_pay(&job, u32::MAX - reward, true).unwrap().own_cr,
            u32::MAX
        );
        assert_eq!(
            plan_hail_pay(&job, u32::MAX - reward + 1, true),
            Err(JobHandInRefusalType::CreditOverflow)
        );

        let poster = station(1);
        assert_eq!(
            plan_hail_pay(&scenario_job(&poster, "walk"), 100, true),
            Err(JobHandInRefusalType::NotDocked),
            "a station job pays docked at its station"
        );
        let hold = ShipInventory::new(&items, 1_000_000, []);
        let here = JobHandInPartner {
            id: poster,
            credits_cr: 10_000,
        };
        assert_eq!(
            plan_job_hand_in(&job, Some(&here), &hold, 100, &Jobs::default()),
            Err(JobHandInRefusalType::WrongStation {
                needed: caller_hull(),
            }),
            "no station hands a hail job in"
        );
    }

    #[test]
    fn a_hail_job_is_handed_in_only_docked_with_its_caller_with_the_whole_stack_aboard() {
        let items = catalog();
        let rations = ItemDesignId::from("Rations");
        let short = ShipInventory::new(&items, 1_000_000, [(rations.clone(), 3)]);
        let full = ShipInventory::new(&items, 1_000_000, [(rations.clone(), 4)]);
        let caller = caller_hull();
        let supply = hail_supply(0);

        assert_eq!(
            plan_hail_hand_in(&supply, None, &full),
            Err(JobHandInRefusalType::NotDocked)
        );
        assert_eq!(
            plan_hail_hand_in(&supply, Some(&station(1)), &full),
            Err(JobHandInRefusalType::WrongStation {
                needed: caller.clone(),
            }),
            "a dock with another body hands nothing in"
        );
        assert_eq!(
            plan_hail_hand_in(&supply, Some(&caller), &short),
            Err(JobHandInRefusalType::ShortItems {
                item: rations,
                need: 4,
                have: 3,
            })
        );
        assert_eq!(plan_hail_hand_in(&supply, Some(&caller), &full), Ok(()));
        assert_eq!(
            plan_hail_hand_in(&hail_distress(1), Some(&caller), &short),
            Ok(()),
            "a distress call asks no goods"
        );
        let poster = station(1);
        assert_eq!(
            plan_hail_hand_in(&scenario_job(&poster, "walk"), Some(&poster), &full),
            Err(JobHandInRefusalType::NotDocked),
            "a station job hands in at its station"
        );
    }
}
