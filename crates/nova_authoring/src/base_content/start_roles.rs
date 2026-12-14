//! Built-in START ROLE content: the six New Game starts.
//!
//! `content gen` serializes this builder into
//! `assets/base/roles/base.content.ron`. The credits follow what a role
//! must buy before it earns: 2,200 cr on the two unarmed hulls, 1,800 cr on
//! the three hulls that start with PDCs and no working income but a fight,
//! 1,500 cr on the salvage hauler, whose first wreck pays in goods. A
//! PDC-armed hull also carries 3,000 PDC rounds in its shared hold, not per
//! mount: 30 whole lots of 100. One start-band escort can empty a 2-PDC
//! hull's 2,000-round load, so 3,000 in the hold is two such fights or more
//! before the first station Buy.
//!
//! Every kit carries three repair kits, hull plates, a frame and two
//! panels, so each start can patch its hull and rebuild one light hull
//! section before it reaches a station that refines.
//!
//! Goals are the roles' finite chains of steps over saved facts. Every
//! role's chain opens with its own count and closes with the same step,
//! one owned station. Each count is three: three hand-ins of the kinds the
//! role's board mix draws most, or for the pirate three ships it raided:
//! any ship it neutralized, a board's own raider as well as a trader. Each
//! step's hand-in pays the same on every role ([`FIRST_STEP_REWARD_CR`],
//! [`STATION_STEP_REWARD_CR`]), so the roles stay level with each other. A
//! charter is a milestone, not an ending: the world plays on past it.

use nova_gameplay::prelude::{
    ItemDesignId, ItemRoleType, JobMixType, ResearchNodeDesignId, RoleIconType, ShipInventoryStock,
};
use nova_scenario::prelude::{
    RoleGoal, RoleGoalStep, RoleGoalType, StartKit, StartRole, StartRoleDifficultyType,
};
use nova_ship::prelude::TORPEDO_SECTION_ID;

use super::{
    items::{FRAME, PANEL, REPAIR_KIT},
    ships::{
        INTERCEPTOR_SHIP_ID, LIGHT_FREIGHTER_SHIP_ID, MINING_TUG_SHIP_ID, PATROL_PICKET_SHIP_ID,
        RAIDER_SHIP_ID, SALVAGE_HAULER_SHIP_ID,
    },
};

/// What the hand-in of a role's own step pays: about three median job
/// rewards, under the first 15 minutes' median gain and above every start
/// kit, so it reads as a step up without skipping the early game.
const FIRST_STEP_REWARD_CR: u32 = 3_000;

/// What the hand-in of the owned-station step pays: about a fifth of a
/// median station at advancement 0, a refit after the big spend.
const STATION_STEP_REWARD_CR: u32 = 10_000;

/// A charter titled `title`: the role's own step of `kind`, then one owned
/// station.
fn charter(title: &str, kind: RoleGoalType) -> RoleGoal {
    RoleGoal {
        title: title.to_string(),
        steps: vec![
            RoleGoalStep {
                kind,
                reward_cr: FIRST_STEP_REWARD_CR,
            },
            RoleGoalStep {
                kind: RoleGoalType::StationsOwned { stations: 1 },
                reward_cr: STATION_STEP_REWARD_CR,
            },
        ],
    }
}

/// Every shipped start role, in the order a picker lists them: by
/// difficulty, one star to three. Industrial is granted Mining Beam,
/// Scavenger Salvage Recovery I and Bounty Hunter Point Defence, each alone,
/// without its needs. Transport's Storage I stays a candidate, not a grant;
/// Military and Pirate grant nothing. Military's one fitted perk is its
/// Serpent bay, above advancement 0.
pub(crate) fn start_role_catalog() -> Vec<StartRole> {
    vec![
        role(
            "industrial",
            "Industrial",
            RoleIconType::Drill,
            StartRoleDifficultyType::One,
            "A mining tug with a bow mining beam and a cargo intake, unarmed. Cut ore from \
             rocks and sell it. Use the fitted mining beam to supply ore for raw-material \
             Delivery jobs.",
            MINING_TUG_SHIP_ID,
            2_200,
            &[
                (ItemRoleType::HullPlate.id(), 15),
                (ItemRoleType::Rations.id(), 25),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            JobMixType::Mining,
            charter("Ore to market", RoleGoalType::OreDeliveries { jobs: 3 }),
            &["base/mining_beam"],
            &[],
            "Mining crews work the rock fields for whoever buys the ore. The tug is old, but \
             it pays.",
        ),
        role(
            "transport",
            "Transport",
            RoleIconType::Container,
            StartRoleDifficultyType::One,
            "A light freighter with a boxy cargo space, five thrusters and no weapons. Buy cargo at \
             one station and sell it at another. Hand in Delivery or Supply jobs if you want \
             to skip escorts.",
            LIGHT_FREIGHTER_SHIP_ID,
            2_200,
            &[
                (ItemRoleType::Rations.id(), 50),
                (ItemRoleType::WaterIce.id(), 50),
                (ItemRoleType::HullPlate.id(), 10),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            JobMixType::Trade,
            charter("A freight line", RoleGoalType::CargoRuns { jobs: 3 }),
            &[],
            &[],
            "Stations need food, water and parts they cannot make. Haulers carry them \
             between stations.",
        ),
        role(
            "scavenger",
            "Scavenger",
            RoleIconType::Claw,
            StartRoleDifficultyType::One,
            "A salvage hauler with the largest start cargo space, a cargo intake, a bow mining \
             beam and one point-defense mount. Pick wrecks clean and sell what you take. Hand \
             in three Salvage jobs; loose salvage sales do not count.",
            SALVAGE_HAULER_SHIP_ID,
            1_500,
            &[
                (ItemRoleType::PdcRound.id(), 3_000),
                (ItemRoleType::HullPlate.id(), 10),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            JobMixType::Salvage,
            charter("A salvage run", RoleGoalType::Recoveries { jobs: 3 }),
            &["base/refit_cost_1"],
            &[],
            "Every fight leaves wrecks behind. Scavengers take what still has a price.",
        ),
        role(
            "bounty_hunter",
            "Bounty Hunter",
            RoleIconType::Star,
            StartRoleDifficultyType::Two,
            "An interceptor with two point-defense mounts. Hunt armed ships for the price \
             on them. Hand in bounties on three distinct ships.",
            INTERCEPTOR_SHIP_ID,
            1_800,
            &[
                (ItemRoleType::PdcRound.id(), 3_000),
                (ItemRoleType::HullPlate.id(), 10),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            JobMixType::Bounty,
            charter("A kill list", RoleGoalType::KillList { hulls: 3 }),
            &["base/pdc_ammo"],
            &[],
            "Some ships carry a price on their hull. Hunters collect it.",
        ),
        role(
            "military",
            "Military",
            RoleIconType::Shield,
            StartRoleDifficultyType::Two,
            "A patrol picket with two point-defense mounts and a torpedo bay on light \
             plate. Answer distress calls and escort haulers past the raiders. Your starting kit \
             has just two torpedoes for the fitted bay.",
            PATROL_PICKET_SHIP_ID,
            1_800,
            &[
                (ItemRoleType::Torpedo.id(), 2),
                (ItemRoleType::PdcRound.id(), 3_000),
                (ItemRoleType::HullPlate.id(), 10),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            JobMixType::Patrol,
            charter("Patrol record", RoleGoalType::Patrols { jobs: 3 }),
            &[],
            // The fitted Serpent bay is the perk: no grant and no ammo
            // research, so a lost bay is placed again only after Torpedo
            // Bays.
            &[TORPEDO_SECTION_ID],
            "Patrol crews start on small pickets and earn larger hulls. Few reach a warship.",
        ),
        role(
            "pirate",
            "Pirate",
            RoleIconType::Blades,
            StartRoleDifficultyType::Three,
            "A raider with two point-defense mounts. Attack cargo ships and take their \
             cargo. Neutralize three ships; taking cargo alone does not count.",
            RAIDER_SHIP_ID,
            1_800,
            &[
                (ItemRoleType::PdcRound.id(), 3_000),
                (ItemRoleType::HullPlate.id(), 10),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            JobMixType::Raid,
            charter("An outlaw's name", RoleGoalType::Outlaw { hulls: 3 }),
            &[],
            &[],
            "Past the patrol routes, a ship full of cargo is a target. Raiders live on what they take.",
        ),
    ]
}

/// One role drawn as `icon` and rated `difficulty`: `hull` with a kit of
/// `credits` and `stock`, whose boards lean to `jobs`, with its charter
/// `goal`, its research `grants` and the above-0 sections its hull fits as
/// `perks`.
#[expect(
    clippy::too_many_arguments,
    reason = "one row of the role table; every field is authored here"
)]
fn role(
    id: &str,
    name: &str,
    icon: RoleIconType,
    difficulty: StartRoleDifficultyType,
    about: &str,
    hull: &str,
    credits: u32,
    stock: &[(&str, u32)],
    jobs: JobMixType,
    goal: RoleGoal,
    grants: &[&str],
    perks: &[&str],
    lore: &str,
) -> StartRole {
    StartRole {
        id: id.into(),
        name: name.to_string(),
        icon,
        difficulty,
        about: about.to_string(),
        hull: hull.into(),
        kit: StartKit {
            credits,
            stock: ShipInventoryStock::new(
                stock
                    .iter()
                    .map(|&(item, count)| (ItemDesignId::from(item), count)),
            ),
        },
        jobs,
        goal,
        research_grants: grants
            .iter()
            .map(|grant| ResearchNodeDesignId::from(*grant))
            .collect(),
        fitted_section_perks: perks.iter().map(ToString::to_string).collect(),
        lore: lore.to_string(),
    }
}
