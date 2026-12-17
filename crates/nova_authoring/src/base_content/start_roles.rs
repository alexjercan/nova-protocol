//! Built-in START ROLE content: the six New Game starts.
//!
//! `content gen` serializes this builder into
//! `assets/base/roles/base.nova`. The credits follow what a role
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
//! Each charter opens with three completions of its own job or milestone,
//! then asks the player to own one station. The referenced jobs price the
//! rewards. Completing a charter does not end the game.

use nova_gameplay::prelude::{
    ItemDesignId, ResearchNodeDesignId, RoleIconType, ShipInventoryStock,
};
use nova_scenario::prelude::{
    RoleGoal, RoleGoalStep, StartKit, StartRole, StartRoleDifficultyType,
};

use super::{
    items::{FRAME, PANEL, REPAIR_KIT},
    ships::{
        self, INTERCEPTOR_SHIP_ID, LIGHT_FREIGHTER_SHIP_ID, MINING_TUG_SHIP_ID,
        PATROL_PICKET_SHIP_ID, RAIDER_SHIP_ID, SALVAGE_HAULER_SHIP_ID,
    },
};
use crate::base_content::items::{HULL_PLATE, PDC_ROUND, RATIONS, TORPEDO, WATER_ICE};

/// What the hand-in of a role's own step pays: about three median job
/// rewards, under the first 15 minutes' median gain and above every start
/// kit, so it reads as a step up without skipping the early game.

/// What the hand-in of the owned-station step pays: about a fifth of a
/// median station at advancement 0, a refit after the big spend.

/// A charter titled `title`: the role's own step of `kind`, then one owned
/// station. A save records a paid step by its id, so the ids stay put when
/// a step is added or the order changes.
fn charter(title: &str, job: &str) -> RoleGoal {
    RoleGoal {
        title: title.into(),
        steps: vec![
            RoleGoalStep {
                id: "role_work".into(),
                job: job.into(),
                count: 3,
            },
            RoleGoalStep {
                id: "first_station".into(),
                job: "base/first_station".into(),
                count: 1,
            },
        ],
    }
}

/// Every shipped start role, in the order a picker lists them: by
/// difficulty, one star to three.
pub(crate) fn start_role_catalog() -> Vec<StartRole> {
    vec![
        role(
            "base/industrial",
            "Industrial",
            RoleIconType::Drill,
            StartRoleDifficultyType::One,
            "A mining tug with a bow mining beam and a cargo intake, unarmed. Cut ore from \
             rocks and sell it. Use the fitted mining beam to supply ore for raw-material \
             Delivery jobs.",
            MINING_TUG_SHIP_ID,
            2_200,
            &[
                (HULL_PLATE, 15),
                (RATIONS, 25),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            charter("Ore to market", "base/ore_delivery"),
            &["base/mining_beam"],
            "Mining crews work the rock fields for whoever buys the ore. The tug is old, but \
             it pays.",
        ),
        role(
            "base/transport",
            "Transport",
            RoleIconType::Container,
            StartRoleDifficultyType::One,
            "A light freighter with a boxy cargo space, five thrusters and no weapons. Buy cargo at \
             one station and sell it at another. Hand in three freight Delivery jobs.",
            LIGHT_FREIGHTER_SHIP_ID,
            2_200,
            &[
                (RATIONS, 50),
                (WATER_ICE, 50),
                (HULL_PLATE, 10),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            charter("A freight line", "base/freight_delivery"),
            &[],
            "Stations need food, water and parts they cannot make. Haulers carry them \
             between stations.",
        ),
        role(
            "base/scavenger",
            "Scavenger",
            RoleIconType::Claw,
            StartRoleDifficultyType::One,
            "A salvage hauler with the largest start cargo space, a cargo intake, a bow mining \
             beam and one point-defense mount. Pick wrecks clean and sell what you take. Hand \
             in three Salvage jobs; loose salvage sales do not count.",
            SALVAGE_HAULER_SHIP_ID,
            1_500,
            &[
                (PDC_ROUND, 3_000),
                (HULL_PLATE, 10),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            charter("A salvage run", "base/salvage_run"),
            &["base/refit_cost_1"],
            "Every fight leaves wrecks behind. Scavengers take what still has a price.",
        ),
        role(
            "base/bounty_hunter",
            "Bounty Hunter",
            RoleIconType::Star,
            StartRoleDifficultyType::Two,
            "An interceptor with two point-defense mounts. Hunt armed ships for the price \
             on them. Hand in bounties on three distinct ships.",
            INTERCEPTOR_SHIP_ID,
            1_800,
            &[
                (PDC_ROUND, 3_000),
                (HULL_PLATE, 10),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            charter("A kill list", "base/raider_bounty"),
            &["base/pdc_ammo"],
            "Some ships carry a price on their hull. Hunters collect it.",
        ),
        role(
            "base/military",
            "Military",
            RoleIconType::Shield,
            StartRoleDifficultyType::Two,
            "A patrol picket with two point-defense mounts and a torpedo bay on light \
             plate. Answer distress calls and escort haulers past the raiders. Your starting kit \
             has just two torpedoes for the fitted bay.",
            PATROL_PICKET_SHIP_ID,
            1_800,
            &[
                (TORPEDO, 2),
                (PDC_ROUND, 3_000),
                (HULL_PLATE, 10),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            charter("Patrol record", "base/patrol_escort"),
            &[],
            "Patrol crews start on small pickets and earn larger hulls. Few reach a warship.",
        ),
        role(
            "base/pirate",
            "Pirate",
            RoleIconType::Blades,
            StartRoleDifficultyType::Three,
            "A raider with two point-defense mounts. Attack cargo ships and take their \
             cargo. Neutralize three ships; taking cargo alone does not count.",
            RAIDER_SHIP_ID,
            1_800,
            &[
                (PDC_ROUND, 3_000),
                (HULL_PLATE, 10),
                (FRAME, 1),
                (PANEL, 2),
                (REPAIR_KIT, 3),
            ],
            charter("An outlaw's name", "base/outlaw_raid"),
            &[],
            "Past the patrol routes, a ship full of cargo is a target. Raiders live on what they take.",
        ),
    ]
}

/// One role drawn as `icon` and rated `difficulty`: `hull` with a kit of
/// `credits` and `stock`, with its charter `goal` and its research `grants`.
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
    goal: RoleGoal,
    grants: &[&str],
    lore: &str,
) -> StartRole {
    StartRole {
        id: id.into(),
        name: name.to_string(),
        icon,
        difficulty,
        about: about.to_string(),
        hull: hull.into(),
        // A `.nova` hull carries no style: the role names the one its block
        // hull is built to wear.
        style: ships::hull_style(hull).to_string(),
        kit: StartKit {
            credits,
            stock: ShipInventoryStock::new(
                stock
                    .iter()
                    .map(|&(item, count)| (ItemDesignId::from(item), count)),
            ),
        },
        cargo: None,
        goal,
        research_grants: grants
            .iter()
            .map(|grant| ResearchNodeDesignId::from(*grant))
            .collect(),
        lore: lore.to_string(),
    }
}
