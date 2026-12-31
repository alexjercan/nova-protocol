//! The achievement catalog: every achievement the game awards, its stable id,
//! its title and what earns it.
//!
//! Closed on purpose. An achievement is a promise to a platform (a Steam
//! achievement is created by hand against its API name), so the set changes
//! with a release, never with content or a mod.

use serde::{Deserialize, Serialize};

/// One achievement.
///
/// The serde name is the stable id: the key in `achievements.ron` and the
/// Steam API name. Renaming a variant's id orphans every record of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AchievementType {
    /// Dock with a station or a ship.
    FirstDock,
    /// Fly one lap of an orbit.
    StableOrbit,
    /// Win the first mission of the campaign.
    AcademyGraduate,
    /// Play a scenario from the Scenarios menu.
    CustomScenario,
    /// Mine ore, then scoop a canister.
    RockBreaker,
    /// Strip a hull to its last section.
    DownToTheBolts,
    /// Sell contraband.
    FreeportRegular,
    /// Hold 10,000 credits.
    #[serde(rename = "credits_10k")]
    Credits10k,
    /// Hold 100,000 credits.
    #[serde(rename = "credits_100k")]
    Credits100k,
    /// Hand in one job.
    FirstContract,
    /// Hand in five jobs.
    #[serde(rename = "contractor_5")]
    Contractor5,
    /// Hand in ten jobs.
    #[serde(rename = "contractor_10")]
    Contractor10,
    /// Defeat one ship.
    FirstBlood,
    /// Dock with a ship the player defeated.
    DeadStickDock,
    /// Take cargo from a ship the player defeated.
    StandAndDeliver,
    /// Defeat a ship with a railgun slug.
    Railgunner,
    /// Defeat 25 ships.
    AceOfTheBelt,
    /// Repair or use a consumable while undocked.
    FieldMechanic,
    /// Add a section at a station.
    CustomRig,
    /// Research a capital technology.
    CapitalClass,
    /// Research a repeating node.
    BleedingEdge,
    /// Buy a station.
    LandlordOfTheVoid,
    /// Take control of an owned station.
    FlyingBrick,
    /// Hire an escort or a station worker.
    Wingman,
    /// Run an owned station's production with a worker on its books.
    Industrialist,
    /// Hand in a distress job.
    GoodSamaritan,
    /// Enter a sector 3,000 km from the origin.
    DeepSpacePioneer,
    /// Buy a ceasefire.
    DiplomaticImmunity,
    /// Get an SOS rescue.
    Mayday,
    /// Complete a start role's charter.
    CharterComplete,
    /// Complete every start role's charter.
    AllRolesCharter,
}

/// The research nodes [`AchievementType::CapitalClass`] accepts: the base
/// game's capital technologies.
pub const CAPITAL_RESEARCH: [&str; 4] = [
    "base/railgun",
    "base/capital_thrust",
    "base/capital_hulls",
    "base/heavy_railgun",
];

/// How far from the world origin a sector centre must be for
/// [`AchievementType::DeepSpacePioneer`], in meters: the radius where the
/// civilization advancement curve reaches its top band.
pub const DEEP_SPACE_RADIUS_M: f32 = 3_000_000.0;

impl AchievementType {
    /// Every achievement, in the order the menu lists them.
    pub const ALL: [Self; 31] = [
        Self::FirstDock,
        Self::StableOrbit,
        Self::AcademyGraduate,
        Self::CustomScenario,
        Self::RockBreaker,
        Self::DownToTheBolts,
        Self::FreeportRegular,
        Self::Credits10k,
        Self::Credits100k,
        Self::FirstContract,
        Self::Contractor5,
        Self::Contractor10,
        Self::FirstBlood,
        Self::DeadStickDock,
        Self::StandAndDeliver,
        Self::Railgunner,
        Self::AceOfTheBelt,
        Self::FieldMechanic,
        Self::CustomRig,
        Self::CapitalClass,
        Self::BleedingEdge,
        Self::LandlordOfTheVoid,
        Self::FlyingBrick,
        Self::Wingman,
        Self::Industrialist,
        Self::GoodSamaritan,
        Self::DeepSpacePioneer,
        Self::DiplomaticImmunity,
        Self::Mayday,
        Self::CharterComplete,
        Self::AllRolesCharter,
    ];

    /// The stable id: the record key and the Steam API name.
    pub const fn id(self) -> &'static str {
        match self {
            Self::FirstDock => "first_dock",
            Self::StableOrbit => "stable_orbit",
            Self::AcademyGraduate => "academy_graduate",
            Self::CustomScenario => "custom_scenario",
            Self::RockBreaker => "rock_breaker",
            Self::DownToTheBolts => "down_to_the_bolts",
            Self::FreeportRegular => "freeport_regular",
            Self::Credits10k => "credits_10k",
            Self::Credits100k => "credits_100k",
            Self::FirstContract => "first_contract",
            Self::Contractor5 => "contractor_5",
            Self::Contractor10 => "contractor_10",
            Self::FirstBlood => "first_blood",
            Self::DeadStickDock => "dead_stick_dock",
            Self::StandAndDeliver => "stand_and_deliver",
            Self::Railgunner => "railgunner",
            Self::AceOfTheBelt => "ace_of_the_belt",
            Self::FieldMechanic => "field_mechanic",
            Self::CustomRig => "custom_rig",
            Self::CapitalClass => "capital_class",
            Self::BleedingEdge => "bleeding_edge",
            Self::LandlordOfTheVoid => "landlord_of_the_void",
            Self::FlyingBrick => "flying_brick",
            Self::Wingman => "wingman",
            Self::Industrialist => "industrialist",
            Self::GoodSamaritan => "good_samaritan",
            Self::DeepSpacePioneer => "deep_space_pioneer",
            Self::DiplomaticImmunity => "diplomatic_immunity",
            Self::Mayday => "mayday",
            Self::CharterComplete => "charter_complete",
            Self::AllRolesCharter => "all_roles_charter",
        }
    }

    /// The achievement with stable id `id`, or `None` for an id this build
    /// does not award.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|achievement| achievement.id() == id)
    }

    /// The title the menu and the unlock notice show.
    pub const fn title(self) -> &'static str {
        match self {
            Self::FirstDock => "Cleared for Departure",
            Self::StableOrbit => "Gravity Well",
            Self::AcademyGraduate => "Academy Graduate",
            Self::CustomScenario => "Off the Beaten Path",
            Self::RockBreaker => "Rock Breaker",
            Self::DownToTheBolts => "Down to the Bolts",
            Self::FreeportRegular => "Freeport Regular",
            Self::Credits10k => "Working Capital",
            Self::Credits100k => "Fat Ledger",
            Self::FirstContract => "Paid in Full",
            Self::Contractor5 => "Reliable Hand",
            Self::Contractor10 => "Veteran Contractor",
            Self::FirstBlood => "First Blood",
            Self::DeadStickDock => "Dead Stick Dock",
            Self::StandAndDeliver => "Stand and Deliver",
            Self::Railgunner => "15 km/s",
            Self::AceOfTheBelt => "Ace of the Belt",
            Self::FieldMechanic => "Field Mechanic",
            Self::CustomRig => "Custom Rig",
            Self::CapitalClass => "Capital Class",
            Self::BleedingEdge => "Bleeding Edge",
            Self::LandlordOfTheVoid => "Landlord of the Void",
            Self::FlyingBrick => "Flying Brick",
            Self::Wingman => "Wingman",
            Self::Industrialist => "Lights On, Shifts Running",
            Self::GoodSamaritan => "Good Samaritan",
            Self::DeepSpacePioneer => "Into the Core",
            Self::DiplomaticImmunity => "Truce Bought",
            Self::Mayday => "Mayday!",
            Self::CharterComplete => "Charter Complete",
            Self::AllRolesCharter => "Six of Six",
        }
    }

    /// What earns it, as the menu's details pane says it.
    pub const fn description(self) -> &'static str {
        match self {
            Self::FirstDock => "Dock with a station or a ship.",
            Self::StableOrbit => "Fly one full lap of an orbit around a planet or a moon.",
            Self::AcademyGraduate => "Complete Cold start.",
            Self::CustomScenario => "Play a scenario from the Scenarios menu.",
            Self::RockBreaker => "Carve ore from an asteroid and scoop a canister into your hold.",
            Self::DownToTheBolts => "Strip a docked wreck down to its last section.",
            Self::FreeportRegular => "Sell contraband at a market that deals in it.",
            Self::Credits10k => "Hold 10,000 credits.",
            Self::Credits100k => "Hold 100,000 credits.",
            Self::FirstContract => "Hand in your first job board contract.",
            Self::Contractor5 => "Hand in 5 job board contracts across your career.",
            Self::Contractor10 => "Hand in 10 job board contracts across your career.",
            Self::FirstBlood => "Destroy or neutralize your first ship.",
            Self::DeadStickDock => "Neutralize a ship and dock to its disabled hull.",
            Self::StandAndDeliver => "Defeat a ship, dock to it and take its cargo.",
            Self::Railgunner => "Destroy or neutralize a ship with a railgun slug.",
            Self::AceOfTheBelt => "Destroy or neutralize 25 ships across your career.",
            Self::FieldMechanic => "Repair a section or use a repair item while undocked.",
            Self::CustomRig => "Add a new section to your ship at a station.",
            Self::CapitalClass => {
                "Research a capital technology: Railgun, Capital Thrust, Capital Hulls or \
                 Heavy Railgun."
            }
            Self::BleedingEdge => "Complete a repeating research node.",
            Self::LandlordOfTheVoid => "Buy your first space station.",
            Self::FlyingBrick => "Take control of a station you own.",
            Self::Wingman => "Hire an escort ship or put a worker on a station you own.",
            Self::Industrialist => {
                "Run a production slot at a station you own while a worker is on its books."
            }
            Self::GoodSamaritan => "Answer a distress call and hand in the job.",
            Self::DeepSpacePioneer => "Enter a sector 3,000 km or more from the origin.",
            Self::DiplomaticImmunity => "Pay a hostile civilization for a ceasefire.",
            Self::Mayday => "Call SOS while stranded and get answered.",
            Self::CharterComplete => "Complete every step of a start role's charter.",
            Self::AllRolesCharter => "Complete the charter of every start role.",
        }
    }

    /// The career count this achievement waits on and the count that earns
    /// it, for a counted achievement; `None` for a one-shot.
    ///
    /// [`AchievementType::AllRolesCharter`] counts against the start roles
    /// the content ships, so it is not here: see
    /// [`AchievementProgress::roles_chartered`](crate::progress::AchievementProgress::roles_chartered).
    pub const fn counter(self) -> Option<(CareerCounterType, u64)> {
        match self {
            Self::Credits10k => Some((CareerCounterType::BestCredits, 10_000)),
            Self::Credits100k => Some((CareerCounterType::BestCredits, 100_000)),
            Self::FirstContract => Some((CareerCounterType::ContractsHandedIn, 1)),
            Self::Contractor5 => Some((CareerCounterType::ContractsHandedIn, 5)),
            Self::Contractor10 => Some((CareerCounterType::ContractsHandedIn, 10)),
            Self::FirstBlood => Some((CareerCounterType::ShipsDefeated, 1)),
            Self::AceOfTheBelt => Some((CareerCounterType::ShipsDefeated, 25)),
            _ => None,
        }
    }

    /// The badge glyph, and the tier inside a set that shares it (0 for an
    /// achievement in no tiered set). The menu badge and the Steam icons both
    /// draw it.
    pub fn glyph(self) -> (AchievementGlyphType, u8) {
        use AchievementGlyphType as G;
        match self {
            Self::FirstDock | Self::DeadStickDock => (G::Dock, 0),
            Self::StableOrbit => (G::Orbit, 0),
            Self::AcademyGraduate | Self::CharterComplete | Self::AllRolesCharter => (G::Star, 0),
            Self::CustomScenario | Self::DeepSpacePioneer => (G::Map, 0),
            Self::RockBreaker => (G::Mine, 0),
            Self::DownToTheBolts | Self::FieldMechanic | Self::CustomRig => (G::Wrench, 0),
            Self::FreeportRegular | Self::StandAndDeliver => (G::Cargo, 0),
            Self::Credits10k => (G::Credits, 1),
            Self::Credits100k => (G::Credits, 2),
            Self::FirstContract => (G::Job, 1),
            Self::Contractor5 => (G::Job, 2),
            Self::Contractor10 => (G::Job, 3),
            Self::FirstBlood => (G::Crosshair, 1),
            Self::AceOfTheBelt => (G::Crosshair, 2),
            Self::Railgunner => (G::Crosshair, 0),
            Self::CapitalClass | Self::BleedingEdge => (G::Tech, 0),
            Self::LandlordOfTheVoid | Self::FlyingBrick | Self::Industrialist => (G::Station, 0),
            Self::Wingman => (G::Fleet, 0),
            Self::GoodSamaritan | Self::DiplomaticImmunity | Self::Mayday => (G::Signal, 0),
        }
    }
}

/// An achievement badge glyph, from the design handoff's icon set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AchievementGlyphType {
    /// Two ports and a clamp.
    Dock,
    /// A body in an inclined orbit.
    Orbit,
    /// A five-point star.
    Star,
    /// A folded chart.
    Map,
    /// A rock with a carve line.
    Mine,
    /// A wrench.
    Wrench,
    /// A cargo crate.
    Cargo,
    /// A credit note.
    Credits,
    /// A job sheet.
    Job,
    /// A gun sight.
    Crosshair,
    /// A research hexagon.
    Tech,
    /// A station cross.
    Station,
    /// Three hulls in formation.
    Fleet,
    /// A beacon and two waves.
    Signal,
}

impl AchievementGlyphType {
    /// Every glyph.
    pub const ALL: [Self; 14] = [
        Self::Dock,
        Self::Orbit,
        Self::Star,
        Self::Map,
        Self::Mine,
        Self::Wrench,
        Self::Cargo,
        Self::Credits,
        Self::Job,
        Self::Crosshair,
        Self::Tech,
        Self::Station,
        Self::Fleet,
        Self::Signal,
    ];

    /// The glyph's file stem.
    pub fn stem(self) -> &'static str {
        match self {
            Self::Dock => "dock",
            Self::Orbit => "orbit",
            Self::Star => "star",
            Self::Map => "map",
            Self::Mine => "mine",
            Self::Wrench => "wrench",
            Self::Cargo => "cargo",
            Self::Credits => "credits",
            Self::Job => "job",
            Self::Crosshair => "crosshair",
            Self::Tech => "tech",
            Self::Station => "station",
            Self::Fleet => "fleet",
            Self::Signal => "signal",
        }
    }

    /// The white-on-transparent mask the menu tints, as an asset path.
    /// Generated by the `achievement_art` example; never hand-edited.
    pub fn asset_path(self) -> String {
        format!("icons/achievements/{}.png", self.stem())
    }
}

/// A career count kept across every save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CareerCounterType {
    /// The most credits the player's controlled hull has held.
    BestCredits,
    /// Job board contracts handed in.
    ContractsHandedIn,
    /// Ships the player destroyed or neutralized.
    ShipsDefeated,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The id is the serde name, so the record and the Steam API name can
    /// never drift apart.
    #[test]
    fn every_id_is_the_serde_name_and_reads_back() {
        for achievement in AchievementType::ALL {
            let written = serde_json::to_value(achievement).expect("an id serializes");
            assert_eq!(written.as_str(), Some(achievement.id()));
            assert_eq!(
                AchievementType::from_id(achievement.id()),
                Some(achievement)
            );
        }
    }
}
