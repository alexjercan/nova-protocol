//! The gallery's mock data: roles and saves. Every page reads from here;
//! the clicks move copies held in the state resources of the root file.

use crate::icons::IconType;

/// A charted content: what a visited cell holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Content {
    Asteroids,
    Rocks,
    Planet,
    Derelicts,
}

/// The station mark variants a preview tells apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StationKind {
    Living,
    Dead,
}

/// A start hull the role cards preview.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hull {
    Cargoa,
    Racer,
}

impl Hull {
    /// The catalog name the role step's hull line shows.
    pub fn display(self) -> &'static str {
        match self {
            Hull::Cargoa => "Cargoa corvette",
            Hull::Racer => "Racer yacht",
        }
    }

    /// The hull's length for the hull line, in metres.
    pub fn length_m(self) -> u32 {
        match self {
            Hull::Cargoa => 70,
            Hull::Racer => 50,
        }
    }
}

/// A start role of the mock New Game: the shared first milestone, then its
/// own line, credits and kit.
pub struct RoleCard {
    pub name: &'static str,
    pub hull: Hull,
    pub then: &'static str,
    pub credits: u32,
    pub kit: &'static [&'static str],
    pub line: &'static str,
    pub icon: IconType,
}

/// The first milestone every role shares.
pub const FIRST_MILESTONE: &str = "Own a station";

pub const ROLES: [RoleCard; 6] = [
    RoleCard {
        name: "Industrial",
        hull: Hull::Cargoa,
        then: "then a mining fleet",
        credits: 6_000,
        kit: &["mining laser", "20 t hold"],
        line: "Starts with a mining laser and a hold.",
        icon: IconType::Raw,
    },
    RoleCard {
        name: "Scavenger",
        hull: Hull::Cargoa,
        then: "then a stocked yard",
        credits: 3_500,
        kit: &["cutter", "salvage drone"],
        line: "Starts with a cutter and a salvage drone.",
        icon: IconType::Recover,
    },
    RoleCard {
        name: "Transport",
        hull: Hull::Cargoa,
        then: "then a trade route",
        credits: 5_000,
        kit: &["40 t hold"],
        line: "Starts with the largest hold.",
        icon: IconType::Bring,
    },
    RoleCard {
        name: "Bounty hunter",
        hull: Hull::Cargoa,
        then: "then a kill list",
        credits: 4_000,
        kit: &["PDC x2", "railgun"],
        line: "Starts with two PDCs and a railgun.",
        icon: IconType::Neutralize,
    },
    RoleCard {
        name: "Military",
        hull: Hull::Cargoa,
        then: "then clear a ring of raiders",
        credits: 8_000,
        kit: &["PDC x2", "torpedoes"],
        line: "Starts with two PDCs and torpedoes.",
        icon: IconType::Escort,
    },
    RoleCard {
        name: "Pirate",
        hull: Hull::Racer,
        then: "then outlive a civilization",
        credits: 2_500,
        kit: &["PDC", "boarding kit"],
        line: "Starts fast, armed and unwelcome.",
        icon: IconType::Pirate,
    },
];

/// One objective of a saved world, as its Load row and details list it.
pub struct SaveObjective {
    pub icon: IconType,
    pub title: &'static str,
    pub have: u32,
    pub need: u32,
}

impl SaveObjective {
    /// Still to do: an unmet milestone or a held job.
    pub fn open(&self) -> bool {
        self.have < self.need
    }
}

/// One saved world on the mock Load page. The fleet counts are what the save
/// holds beside the player's own hull; the details list only the ones above
/// zero.
pub struct SaveCard {
    pub world: &'static str,
    pub role: usize,
    pub hull: Hull,
    pub owned_ships: u32,
    pub escorts: u32,
    pub owned_stations: u32,
    pub objectives: &'static [SaveObjective],
    pub play_time: &'static str,
    pub saved_rel: &'static str,
    pub saved_at: &'static str,
    pub seed: u64,
    pub sector: &'static str,
    pub credits: u32,
    pub version: &'static str,
    /// How many cells the save has visited around its start, for the preview.
    pub explored: u32,
}

impl SaveCard {
    /// How many objectives are still open.
    pub fn open_count(&self) -> usize {
        self.objectives.iter().filter(|o| o.open()).count()
    }
}

pub const RUNNING_VERSION: &str = "v0.14.0";

pub const SAVES: [SaveCard; 4] = [
    SaveCard {
        world: "Dust Gate run",
        role: 2,
        hull: Hull::Cargoa,
        owned_ships: 0,
        escorts: 2,
        owned_stations: 1,
        objectives: &[
            SaveObjective {
                icon: IconType::Milestone,
                title: "Own a station",
                have: 1,
                need: 1,
            },
            SaveObjective {
                icon: IconType::Recover,
                title: "Recover 3 crates of parts",
                have: 1,
                need: 3,
            },
        ],
        play_time: "02:14:07",
        saved_rel: "2 h ago",
        saved_at: "2026-10-17 09:41",
        seed: 8_841_201_337,
        sector: "(3,3) Dust Gate",
        credits: 12_450,
        version: "v0.14.0",
        explored: 11,
    },
    SaveCard {
        world: "Second yard",
        role: 1,
        hull: Hull::Cargoa,
        owned_ships: 0,
        escorts: 0,
        owned_stations: 0,
        objectives: &[
            SaveObjective {
                icon: IconType::Milestone,
                title: "Own a station",
                have: 0,
                need: 1,
            },
            SaveObjective {
                icon: IconType::Bring,
                title: "Bring 6 t hull plate",
                have: 2,
                need: 6,
            },
            SaveObjective {
                icon: IconType::Escort,
                title: "Escort hauler to Cinder",
                have: 0,
                need: 1,
            },
        ],
        play_time: "00:48:22",
        saved_rel: "yesterday",
        saved_at: "2026-10-16 22:05",
        seed: 1_923_775,
        sector: "(2,4) Wreck field",
        credits: 2_980,
        version: "v0.14.0",
        explored: 5,
    },
    SaveCard {
        world: "Line",
        role: 4,
        hull: Hull::Cargoa,
        owned_ships: 3,
        escorts: 0,
        owned_stations: 1,
        objectives: &[SaveObjective {
            icon: IconType::Milestone,
            title: "Own a station",
            have: 1,
            need: 1,
        }],
        play_time: "05:30:51",
        saved_rel: "3 d ago",
        saved_at: "2026-10-14 18:12",
        seed: 55_017,
        sector: "(1,2) Ash orbit",
        credits: 71_020,
        version: "v0.13.2",
        explored: 19,
    },
    SaveCard {
        world: "Empire",
        role: 0,
        hull: Hull::Racer,
        owned_ships: 2,
        escorts: 1,
        owned_stations: 2,
        objectives: &[
            SaveObjective {
                icon: IconType::Milestone,
                title: "Own a station",
                have: 1,
                need: 1,
            },
            SaveObjective {
                icon: IconType::Neutralize,
                title: "Neutralize a raider hull",
                have: 0,
                need: 1,
            },
        ],
        play_time: "01:05:00",
        saved_rel: "1 w ago",
        saved_at: "2026-10-10 11:00",
        seed: 7_777,
        sector: "(3,2) Vane Dock",
        credits: 23_400,
        version: "v0.14.0",
        explored: 8,
    },
];

pub const INITIAL_SEED: u64 = 8_841_201_337;

/// A small LCG step, so Randomize always moves the seed.
pub fn next_seed(seed: u64) -> u64 {
    seed.wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407)
        % 10_000_000_000
}

/// A stateless hash, for the seeded previews.
pub fn hash(seed: u64, salt: u64) -> u64 {
    let mut x = seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

pub fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
