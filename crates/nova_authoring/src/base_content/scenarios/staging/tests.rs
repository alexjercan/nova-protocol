//! Structural pins for the practice ranges.
//!
//! These enforce what makes a drill a drill - it ends, both ways; it hands
//! over every verb it asks for; its board carries one live line at a time;
//! every chip it lights goes out again - rather than a transcript of the
//! lines. A rewrite of what a level says should not touch an assertion below.

use std::collections::BTreeSet;

use nova_events::prelude::{Meters, Meters3};

use super::{
    world::{Haven, HAVENS},
    *,
};
use crate::base_content::{
    assets::BaseContentAssets,
    scenarios::{
        practice::{self, PRACTICE_HIRE_ID, PRACTICE_ORDERS_ID},
        tutorial::MERCHANT_FLAG_ID,
    },
};

fn ranges() -> Vec<ScenarioConfig> {
    practice::catalog(&BaseContentAssets::from_paths())
}

/// Every action in the scenario, flattened through every chain: a drill's
/// ending lives one sequence step down, so a shallow scan would miss it.
fn all_actions(config: &ScenarioConfig) -> Vec<EventActionConfig> {
    let mut actions = Vec::new();
    for action in config.events.iter().flat_map(|event| event.actions.iter()) {
        action.walk(&mut |action| actions.push(action.clone()));
    }
    actions
}

fn outcomes(config: &ScenarioConfig, kind: ScenarioOutcomeKind) -> usize {
    all_actions(config)
        .iter()
        .filter(|action| matches!(action, EventActionConfig::Outcome(outcome) if outcome.outcome == kind))
        .count()
}

/// More than any hull a level hands the player reaches from its root.
const PILOT_REACH: Meters = Meters(75.0);

/// Where the level puts the player's ship.
fn trainer_start(config: &ScenarioConfig) -> Meters3 {
    all_actions(config)
        .into_iter()
        .find_map(|action| match action {
            EventActionConfig::SpawnScenarioObject(object) if object.base.id == ID_TRAINER => {
                Some(object.base.position)
            }
            _ => None,
        })
        .expect("every level spawns the trainer")
}

/// The trainer's helm as the drill spawns it.
fn spawned_helm(config: &ScenarioConfig) -> ShipCapabilities {
    all_actions(config)
        .into_iter()
        .find_map(|action| match action {
            EventActionConfig::SpawnScenarioObject(object) if object.base.id == ID_TRAINER => {
                match object.kind {
                    ScenarioObjectKind::Spaceship(ship) => Some(ship.capabilities),
                    _ => None,
                }
            }
            _ => None,
        })
        .expect("every drill spawns the trainer")
}

/// A drill ENDS. Flying the last beat raises the VICTORY banner (a level may
/// have one ending line per result, each with its own banner), and losing
/// the trainer raises DEFEAT - twice over, because a hull can be shot to
/// pieces or merely left unable to fight, and a drill the player cannot fly
/// out of is over either way.
#[test]
fn every_drill_ends_both_ways() {
    for config in ranges() {
        assert!(
            outcomes(&config, ScenarioOutcomeKind::Victory) >= 1,
            "{} must end in a VICTORY",
            config.id
        );
        assert!(
            outcomes(&config, ScenarioOutcomeKind::Defeat) >= 2,
            "{} must lose on both a destroyed and a neutralized trainer",
            config.id
        );
    }
}

/// The VICTORY queues nothing behind it: a drill is not a chapter, so the
/// overlay offers Main Menu alone and the player lands back at the handbook.
/// The DEFEAT queues the drill itself, which is what makes the overlay's
/// button a Retry rather than a trip through the menu.
#[test]
fn a_won_drill_queues_nothing_and_a_lost_one_queues_itself() {
    for config in ranges() {
        let queued: Vec<String> = all_actions(&config)
            .into_iter()
            .filter_map(|action| match action {
                EventActionConfig::NextScenario(next) => Some(next.scenario_id),
                _ => None,
            })
            .collect();
        assert_eq!(
            queued,
            vec![config.id.clone(); outcomes(&config, ScenarioOutcomeKind::Defeat)],
            "{} must queue only itself, once per way of losing it",
            config.id
        );
    }
}

/// A chip a drill lights names a key the ship answers. A lit verb the helm
/// withholds is a task nobody can do.
#[test]
fn a_drill_hands_over_every_verb_it_lights() {
    for config in ranges() {
        let helm = spawned_helm(&config);
        for action in all_actions(&config) {
            let EventActionConfig::HintEmphasisSet(hint) = action else {
                continue;
            };
            let answers = match hint.verb.as_str() {
                "STOP" => helm.stop_enabled,
                "RCS" => helm.rcs_enabled,
                "RADAR" => helm.lock_enabled,
                "GOTO" => helm.goto_enabled,
                "ORBIT" => helm.orbit_enabled,
                "DOCK" => helm.dock_enabled,
                _ => true,
            };
            assert!(
                answers,
                "{} lights {} and withholds it",
                config.id, hint.verb
            );
        }
    }
}

/// One live line on the board. Every objective a drill posts is posted once
/// and completed once, so no beat leaves its line standing under the next one
/// - which the event world would take as a duplicate and warn about.
#[test]
fn every_objective_a_drill_posts_is_posted_once_and_completed_once() {
    for config in ranges() {
        let mut posted: Vec<String> = Vec::new();
        let mut completed: Vec<String> = Vec::new();
        for action in all_actions(&config) {
            match action {
                EventActionConfig::Objective(objective) => posted.push(objective.id),
                EventActionConfig::ObjectiveComplete(objective) => completed.push(objective.id),
                _ => {}
            }
        }
        let unique: BTreeSet<&String> = posted.iter().collect();
        assert_eq!(
            unique.len(),
            posted.len(),
            "{} posts an objective id twice: {posted:?}",
            config.id
        );
        posted.sort();
        completed.sort();
        assert_eq!(
            posted, completed,
            "{} must complete every objective it posts",
            config.id
        );
    }
}

/// Every chip a drill lights goes out again when its beat ends, so a range
/// never leaves a verb pulsing at a player who has already used it.
#[test]
fn every_chip_a_drill_lights_is_cleared_again() {
    for config in ranges() {
        let mut lit: Vec<String> = Vec::new();
        let mut cleared: Vec<String> = Vec::new();
        for action in all_actions(&config) {
            match action {
                EventActionConfig::HintEmphasisSet(hint) => lit.push(hint.verb),
                EventActionConfig::HintEmphasisClear(hint) => cleared.push(hint.verb),
                _ => {}
            }
        }
        lit.sort();
        cleared.sort();
        assert_eq!(lit, cleared, "{} lights a chip it never clears", config.id);
    }
}

/// The role is the whole enforcement of "a practice range is purpose-built":
/// it keeps a drill out of the Scenarios picker and out of every campaign, and
/// it is what a lesson's `practice` field is checked against.
#[test]
fn no_drill_is_a_chapter() {
    for config in ranges() {
        assert!(
            config.role.is_lesson(),
            "{} must declare role: Lesson",
            config.id
        );
    }
}

/// The open-world levels are written against generated stations: their place,
/// their free port and their friendly crew. A change to the generator moves
/// them, and then the level starts in empty space or inside a hull. Every
/// other check reads the authored numbers, so only this one sees it.
#[test]
fn every_open_world_level_finds_its_station_where_it_is_written() {
    assert_the_havens_stand(&HAVENS, &ranges(), true);
}

/// Generate the cell of each haven and look for its station and its port. A
/// `living` station also has a friendly crew. `levels` holds the levels the
/// havens name.
pub(in crate::base_content::scenarios) fn assert_the_havens_stand(
    havens: &[Haven],
    levels: &[ScenarioConfig],
    living: bool,
) {
    use nova_assets::{prelude::LoadedSectionPacks, test_support as fixture};
    use nova_events::prelude::{SectorCoord, WorldExtentType};
    use nova_gameplay::prelude::{
        GameCargoTables, GameItems, GameRecipes, GameResearchTree, GravitySettings, GravityWell,
        RelationType, WorkerRunType,
    };
    use nova_ship::prelude::{GameStyles, SectionKind};
    use nova_world::prelude::{
        SectorGenerationInput, SectorGenerator, SectorShipConditionType, WorldGeometry,
    };
    use nova_world_base::prelude::{seeded_relation, NovaLayeredWorld, OPEN_WORLD_SECTOR_EDGE};

    let root = tempfile::tempdir().expect("a temporary asset root");
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/base");
    std::os::unix::fs::symlink(
        shipped.canonicalize().expect("the shipped base exists"),
        root.path().join("base"),
    )
    .expect("link the shipped base");
    fixture::write_asset(
        root.path(),
        "mods.catalog.ron",
        r#"(mods: [(id: "base", bundle: "base/base.bundle.ron", base: true)])"#,
    );
    let app = fixture::load_catalog_and_merge(root.path(), &["base"]);
    let world = app.world();
    let packs = world.resource::<LoadedSectionPacks>();

    for haven in havens {
        let level = haven.level;
        let coord = SectorCoord::new(haven.cell[0], haven.cell[1], haven.cell[2]);
        let generator = NovaLayeredWorld::from_loaded(
            packs,
            world.resource::<GameStyles>(),
            world.resource::<GameItems>(),
            world.resource::<GameRecipes>(),
            world.resource::<GameResearchTree>(),
            world.resource::<GameCargoTables>(),
            world.resource::<RockDesigns>(),
            WorldExtentType::Sectors(vec![coord]),
        )
        .unwrap_or_else(|faults| panic!("the shipped content arms the generator: {faults:?}"));
        let cell = generator
            .generate(SectorGenerationInput {
                seed: haven.seed,
                geometry: WorldGeometry {
                    sector_edge: OPEN_WORLD_SECTOR_EDGE,
                },
                coord,
            })
            .unwrap_or_else(|fault| panic!("'{level}': {fault:?}"));
        let station = cell
            .stations
            .iter()
            .find(|station| station.id.to_string() == haven.station)
            .unwrap_or_else(|| panic!("'{level}': no station {}", haven.station));
        assert!(
            station.position.distance(haven.heart).get() < 5.0,
            "'{level}': the station stands at {:?}",
            station.position
        );
        // The world holds a station back while the player's hull reaches into
        // its clearance, so a pilot who starts there waits for it forever.
        let start = levels
            .iter()
            .find(|config| config.id == level)
            .map(trainer_start)
            .unwrap_or_else(|| panic!("'{level}': no such level"));
        assert!(
            start.distance(station.position) > station.clearance + PILOT_REACH,
            "'{level}': the pilot at {start:?} keeps the station from spawning"
        );
        // A ship at rest falls to the planetoid while the player still reads.
        for planet in &cell.planets {
            let well = GravityWell::from_mass(
                planet.config.mass,
                planet.config.body_radius().to_engine(),
                &GravitySettings::default(),
            );
            let reach = Meters::from_engine(well.soi_radius);
            assert!(
                start.distance(planet.position) > reach + PILOT_REACH,
                "'{level}': the pilot at {start:?} rests in the pull of {} at {:?}, {reach:?} wide",
                planet.name,
                planet.position
            );
        }
        assert_eq!(station.spawn.derelict, !living, "'{level}': its power");
        assert!(
            !living || seeded_relation(&station.civilization) == RelationType::Ally,
            "'{level}': hiring and buying are for allies"
        );
        if [PRACTICE_HIRE_ID, PRACTICE_ORDERS_ID, MERCHANT_FLAG_ID].contains(&level) {
            // The one station of the cell gives its trader no trip, so the
            // trader waits for a hire. A ship from elsewhere may disable it,
            // and then the player has nobody to hire.
            assert!(
                cell.ships.iter().any(|ship| ship
                    .assignment
                    .as_ref()
                    .is_some_and(|work| work.run == WorkerRunType::Trade)),
                "'{level}': no trader to hire"
            );
            let stranger = cell.ships.iter().find(|ship| {
                ship.condition == SectorShipConditionType::Intact && ship.assignment.is_none()
            });
            assert!(
                stranger.is_none(),
                "'{level}': {:?} may fight the ships for hire",
                stranger.map(|ship| &ship.id)
            );
        }
        let nova_scenario::prelude::StationDesignSource::Inline(design) = &station.spawn.design
        else {
            panic!("'{level}': a generated station writes its hull out");
        };
        let port = design.hull.sections.iter().any(|section| {
            let docks = match &section.source {
                SectionSource::Prototype { id, .. } => packs
                    .packs
                    .iter()
                    .flat_map(|pack| &pack.sections)
                    .any(|design| {
                        design.base.id == id.as_str()
                            && matches!(design.kind, SectionKind::Docking(_))
                    }),
                SectionSource::Inline(config) => matches!(config.kind, SectionKind::Docking(_)),
            };
            let place = Meters3(
                station.position.get()
                    + station.rotation * Meters3::from_engine(section.position).get(),
            );
            let way = station.rotation * section.rotation * Vec3::NEG_Z;
            docks
                && place.distance(haven.port).get() < 2.0
                && way.dot(haven.out.normalize()) > 0.999
        });
        assert!(port, "'{level}': no port at {:?}", haven.port);
    }
}
