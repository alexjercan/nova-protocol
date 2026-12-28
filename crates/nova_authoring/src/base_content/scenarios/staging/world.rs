//! The generated stations that practice levels and story chapters fly at.
//!
//! Stations, trade and civilizations exist only where the generator runs, so
//! such a level flies in one cell of the generated world on a fixed seed. No
//! two levels share a station. [`Haven`] names the station, and `tests.rs`
//! generates each cell again to check that it still stands there.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;

use super::{
    level::{with_pages, Beat},
    stage::*,
    trainer_at, ID_TRAINER,
};
use crate::{
    base_content::scenarios::{
        practice::{
            PRACTICE_DELIVERY_ID, PRACTICE_HIRE_ID, PRACTICE_MARKET_ID, PRACTICE_ORDERS_ID,
            PRACTICE_OWNER_ID, PRACTICE_PEACE_ID, PRACTICE_PRODUCTION_ID, PRACTICE_REFIT_ID,
            PRACTICE_REFURBISH_ID, PRACTICE_RESCUE_ID, PRACTICE_RESEARCH_ID, PRACTICE_VISIT_ID,
        },
        HINT_DOCK, HINT_RADAR, HINT_RCS,
    },
    scenario_helpers::prelude::*,
};

/// The bounds' banner, the same in every level here.
const LEFT: &str = "You left the practice area. Starting again.";

/// How far the freighter's collar waits from the port it faces, centre to
/// centre: one short slide on the jets. Any closer and the hull reaches into
/// the station's clearance, and the world does not spawn the station.
const BERTH_GAP: f32 = 75.0;
/// The light freighter's port collar in the hull's own frame.
const COLLAR: Vec3 = Vec3::new(-20.0, 0.0, -20.0);

/// The one station a level is about, as the generator places it.
#[derive(Clone, Copy)]
pub(crate) struct Haven {
    /// The level that flies here, for the test that generates its cell again.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "only the generator test names the level")
    )]
    pub(crate) level: &'static str,
    /// The world's seed.
    pub(crate) seed: u32,
    /// The one cell the world holds.
    pub(crate) cell: [i32; 3],
    /// The station's generated id.
    pub(crate) station: &'static str,
    /// The middle of the station.
    pub(crate) heart: Meters3,
    /// The port the generator keeps free, and the way it looks.
    pub(crate) port: Meters3,
    /// Unit direction out of the port.
    pub(crate) out: Vec3,
    /// The practice area round the station.
    pub(crate) radius: f32,
}

/// The first station of the cell at the origin.
const ORIGIN_STATION: &str = "sector_0_0_0_cluster_0_0_0_station_0";
/// The first station of the cell two north of the origin.
const NORTH_STATION: &str = "sector_0_0_n2_cluster_0_0_n1_station_0";

const fn at(x: f32, y: f32, z: f32) -> Meters3 {
    Meters3::new(x, y, z)
}

pub(crate) const VISIT: Haven = Haven {
    level: PRACTICE_VISIT_ID,
    seed: 457,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(8_845.0, -3_530.0, -2_997.0),
    port: at(8_760.8, -3_530.2, -2_837.6),
    out: Vec3::new(-0.467, 0.0, 0.884),
    radius: 6_000.0,
};
pub(crate) const DELIVERY: Haven = Haven {
    level: PRACTICE_DELIVERY_ID,
    seed: 34,
    cell: [0, 6, -6],
    station: "sector_0_6_n6_cluster_0_4_n4_station_0",
    heart: at(2_135.0, 190_752.0, -196_082.0),
    port: at(2_160.3, 190_751.8, -196_259.9),
    out: Vec3::new(0.14, 0.0, -0.99),
    radius: 7_000.0,
};
pub(crate) const MARKET: Haven = Haven {
    level: PRACTICE_MARKET_ID,
    seed: 213,
    cell: [0, 0, -2],
    station: NORTH_STATION,
    heart: at(591.0, -2_594.0, -56_719.0),
    port: at(744.6, -2_593.6, -56_625.6),
    out: Vec3::new(0.85, 0.0, 0.52),
    radius: 6_000.0,
};
pub(crate) const HIRE: Haven = Haven {
    level: PRACTICE_HIRE_ID,
    seed: 145,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(696.0, 8_263.0, 7_478.0),
    port: at(545.6, 8_263.3, 7_378.2),
    out: Vec3::new(-0.83, 0.0, -0.55),
    radius: 7_000.0,
};
pub(crate) const OWNER: Haven = Haven {
    level: PRACTICE_OWNER_ID,
    seed: 103,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(-459.0, -3_589.0, -2_614.0),
    port: at(-636.5, -3_588.9, -2_642.2),
    out: Vec3::new(-0.99, 0.0, -0.16),
    radius: 6_000.0,
};
pub(crate) const PEACE: Haven = Haven {
    level: PRACTICE_PEACE_ID,
    seed: 66,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(-4_674.0, -1_206.0, 2_383.0),
    port: at(-4_544.4, -1_205.9, 2_508.1),
    out: Vec3::new(0.72, 0.0, 0.69),
    radius: 10_000.0,
};
pub(crate) const BREAKDOWN: Haven = Haven {
    level: PRACTICE_RESCUE_ID,
    seed: 158,
    cell: [1, 0, 0],
    station: "sector_1_0_0_cluster_1_0_0_station_0",
    heart: at(38_287.0, -501.0, -2_703.0),
    port: at(38_255.2, -501.0, -2_525.3),
    out: Vec3::new(-0.17, 0.0, 0.98),
    radius: 9_000.0,
};
pub(crate) const RESEARCH: Haven = Haven {
    level: PRACTICE_RESEARCH_ID,
    seed: 130,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(-107.0, 6_937.0, 2_741.0),
    port: at(50.1, 6_936.8, 2_652.9),
    out: Vec3::new(0.87, 0.0, -0.49),
    radius: 7_000.0,
};
pub(crate) const SALVAGE: Haven = Haven {
    level: PRACTICE_REFURBISH_ID,
    seed: 300,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(839.0, -3_197.0, -3_003.0),
    port: at(789.3, -3_197.0, -3_175.7),
    out: Vec3::new(-0.28, 0.0, -0.96),
    radius: 7_000.0,
};
pub(crate) const REFIT: Haven = Haven {
    level: PRACTICE_REFIT_ID,
    seed: 385,
    cell: [0, 0, -2],
    station: NORTH_STATION,
    heart: at(-3_454.0, -2_771.0, -58_177.0),
    port: at(-3_622.3, -2_771.3, -58_241.8),
    out: Vec3::new(-0.93, 0.0, -0.36),
    radius: 6_000.0,
};

pub(crate) const HOLD: Haven = Haven {
    level: PRACTICE_ORDERS_ID,
    seed: 70,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(7_549.0, 509.0, -2_404.0),
    port: at(7_691.5, 509.0, -2_294.2),
    out: Vec3::new(0.79, 0.0, 0.61),
    radius: 6_000.0,
};
pub(crate) const WORKSHOP: Haven = Haven {
    level: PRACTICE_PRODUCTION_ID,
    seed: 151,
    cell: [0, -6, 0],
    station: "sector_0_n6_0_cluster_0_n4_0_station_0",
    heart: at(1_002.0, -193_088.0, -7_273.0),
    port: at(841.4, -193_088.1, -7_191.4),
    out: Vec3::new(-0.89, 0.0, 0.45),
    radius: 6_000.0,
};

/// Every station the practice levels are written against.
#[cfg(test)]
pub(crate) const HAVENS: [Haven; 12] = [
    VISIT, DELIVERY, MARKET, HIRE, HOLD, OWNER, WORKSHOP, PEACE, BREAKDOWN, RESEARCH, SALVAGE,
    REFIT,
];

impl Haven {
    /// The generated world: this one cell, closed round the station. The run
    /// shows the Map, Comms and `pages`.
    pub(crate) fn world(&self, pages: &[InterfaceFeatureType]) -> ScenarioWorldType {
        let [x, y, z] = self.cell;
        ScenarioWorldType::Generated(GeneratedWorldConfig {
            seed: Some(self.seed),
            bounds: Some(ScenarioBoundsConfig {
                position: self.heart,
                radius: Meters(self.radius),
            }),
            extent: WorldExtentType::Sectors(vec![SectorCoord::new(x, y, z)]),
            interface: with_pages(pages),
        })
    }

    /// `along` meters out of the port and `beside` meters to its right.
    pub(crate) fn off(&self, along: f32, beside: f32) -> Meters3 {
        let right = self.out.cross(Vec3::Y).normalize();
        self.port + Meters3(self.out.normalize() * along + right * beside)
    }

    /// `pilot` at rest in front of the port, collar to port: the approach is
    /// the subject of one level and one slide in the others.
    pub(crate) fn moored(&self, pilot: Pilot) -> Pilot {
        self.berth(pilot, COLLAR)
    }

    /// [`Haven::moored`] for a hull whose port collar, on its left side, is at
    /// `collar` in the hull's own frame.
    pub(crate) fn berth(&self, mut pilot: Pilot, collar: Vec3) -> Pilot {
        // The collar looks down the hull's own -X, so +X looks out of the port.
        let turn = Quat::from_rotation_y((-self.out.z).atan2(self.out.x));
        pilot.rotation = turn;
        pilot.position = self.off(BERTH_GAP, 0.0) - Meters3(turn * collar);
        pilot
    }

    /// `pilot` at rest `along` meters out, nose on the station.
    pub(crate) fn inbound(&self, pilot: Pilot, along: f32, beside: f32) -> Pilot {
        let from = self.off(along, beside);
        pilot.standing(from, (self.heart - from).get())
    }

    pub(crate) fn light(&self, prefix: &str, degrees: f32, sun: Srgba) -> Vec<EventActionConfig> {
        light(prefix, self.heart, degrees, sun)
    }

    /// The level's way out of bounds.
    pub(crate) fn edge(
        &self,
    ) -> (
        &'static str,
        (EventConfig, Vec<EventFilterConfig>),
        &'static str,
    ) {
        (
            "left_the_area",
            (
                EventConfig::OnExit,
                vec![entity_pair(BOUNDS_AREA_ID, ID_TRAINER)],
            ),
            LEFT,
        )
    }

    /// Dock with this station.
    pub(crate) fn dock_beat(&self, line: &'static str) -> Beat {
        Beat::new("Dock with the station.")
            .say(line)
            .hint(HINT_RADAR)
            .hint(HINT_RCS)
            .hint(HINT_DOCK)
            .at(self.station, "STATION")
            .on(EventConfig::OnDocked, [trainer_at(self.station)])
    }
}
