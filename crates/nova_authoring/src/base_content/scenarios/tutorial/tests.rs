//! Structural pins for the tutorial stories.
//!
//! These enforce what makes a chapter playable - it ends, both ways; it goes
//! on to the next one; every key it asks for answers; its board carries one
//! live line at a time; every voice has a face - rather than a transcript of
//! the lines. A dialogue or pacing pass should not touch an assertion below.

use std::collections::{BTreeMap, BTreeSet};

use nova_ship::prelude::*;

use super::{range::*, *};
use crate::base_content::{scenarios::staging::tests::assert_the_havens_stand, ships};

fn stories() -> Vec<ScenarioConfig> {
    catalog(&BaseContentAssets::from_paths())
}

fn chapter(id: &str) -> ScenarioConfig {
    stories()
        .into_iter()
        .find(|chapter| chapter.id == id)
        .unwrap_or_else(|| panic!("no chapter '{id}'"))
}

/// Every action in the scenario, flattened through every chain.
fn all_actions(config: &ScenarioConfig) -> Vec<EventActionConfig> {
    let mut actions = Vec::new();
    for action in config.events.iter().flat_map(|event| event.actions.iter()) {
        action.walk(&mut |action| actions.push(action.clone()));
    }
    actions
}

fn spawned(config: &ScenarioConfig, id: &str) -> Option<ScenarioObjectConfig> {
    all_actions(config)
        .into_iter()
        .find_map(|action| match action {
            EventActionConfig::SpawnScenarioObject(object) if object.base.id == id => Some(object),
            _ => None,
        })
}

/// The health one spawn patch gives a named section, or `None` when the spawn
/// leaves that section as the design built it.
fn patched_health(ship: &SpaceshipConfig, section: &str) -> Option<f32> {
    let ShipDesignSource::Prototype {
        section_patches, ..
    } = &ship.design
    else {
        return None;
    };
    section_patches.get(section)?.config.health
}

fn player(config: &ScenarioConfig) -> SpaceshipConfig {
    match spawned(config, ID_TRAINER).map(|object| object.kind) {
        Some(ScenarioObjectKind::Spaceship(ship)) => ship,
        _ => panic!("{} spawns no player ship", config.id),
    }
}

/// A chapter is won one time and then names the one after it, so that the
/// player can go straight on. Each way to lose starts the same chapter again.
#[test]
fn every_chapter_ends_both_ways_and_leads_to_the_next() {
    for story in [CADET_CHAPTERS, CASTAWAY_CHAPTERS, MERCHANT_CHAPTERS] {
        for (index, id) in story.iter().enumerate() {
            let config = chapter(id);
            let (mut won, mut lost) = (0, 0);
            let mut queued: Vec<String> = Vec::new();
            for action in all_actions(&config) {
                match action {
                    EventActionConfig::Outcome(outcome) => match outcome.outcome {
                        ScenarioOutcomeKind::Victory => won += 1,
                        ScenarioOutcomeKind::Defeat => lost += 1,
                    },
                    EventActionConfig::NextScenario(next) => queued.push(next.scenario_id),
                    _ => {}
                }
            }
            assert_eq!(won, 1, "{id} must end in exactly one VICTORY");
            assert!(
                lost >= 2,
                "{id} must lose on a destroyed and a neutralized ship"
            );
            let retries = queued.iter().filter(|next| next == id).count();
            assert_eq!(retries, lost, "{id} must offer itself again on each defeat");
            queued.retain(|next| next != id);
            let after: Vec<String> = story
                .get(index + 1)
                .map(ToString::to_string)
                .into_iter()
                .collect();
            assert_eq!(queued, after, "{id} leads to the next chapter alone");
        }
    }
}

/// A key that a task lights answers: the ship spawns with the verb, or the
/// chapter hands it over.
#[test]
fn a_chapter_hands_over_every_verb_it_lights() {
    for config in stories() {
        let helm = player(&config).capabilities;
        let mut verbs = BTreeMap::from([
            ("STOP", helm.stop_enabled),
            ("RCS", helm.rcs_enabled),
            ("RADAR", helm.lock_enabled),
            ("GOTO", helm.goto_enabled),
            ("ORBIT", helm.orbit_enabled),
            ("DOCK", helm.dock_enabled),
        ]);
        let actions = all_actions(&config);
        for action in &actions {
            let granted = match action {
                EventActionConfig::SetShipCapabilityStop(grant) if grant.enabled => "STOP",
                EventActionConfig::SetShipCapabilityRcs(grant) if grant.enabled => "RCS",
                EventActionConfig::SetShipCapabilityLock(grant) if grant.enabled => "RADAR",
                EventActionConfig::SetShipCapabilityGoto(grant) if grant.enabled => "GOTO",
                EventActionConfig::SetShipCapabilityOrbit(grant) if grant.enabled => "ORBIT",
                _ => continue,
            };
            verbs.insert(granted, true);
        }
        for action in &actions {
            if let EventActionConfig::HintEmphasisSet(hint) = action {
                assert!(
                    verbs.get(hint.verb.as_str()).copied().unwrap_or(true),
                    "{} lights {} and withholds it",
                    config.id,
                    hint.verb
                );
            }
        }
    }
}

/// One live line on the board, and no key left pulsing after its task.
#[test]
fn every_task_and_every_chip_ends_with_its_beat() {
    for config in stories() {
        let (mut posted, mut completed) = (Vec::new(), Vec::new());
        let (mut lit, mut cleared) = (Vec::new(), Vec::new());
        for action in all_actions(&config) {
            match action {
                EventActionConfig::Objective(objective) => posted.push(objective.id),
                EventActionConfig::ObjectiveComplete(objective) => completed.push(objective.id),
                EventActionConfig::HintEmphasisSet(hint) => lit.push(hint.verb),
                EventActionConfig::HintEmphasisClear(hint) => cleared.push(hint.verb),
                _ => {}
            }
        }
        let unique: BTreeSet<&String> = posted.iter().collect();
        assert_eq!(
            unique.len(),
            posted.len(),
            "{} posts a task twice",
            config.id
        );
        for list in [&mut posted, &mut completed, &mut lit, &mut cleared] {
            list.sort();
        }
        assert_eq!(posted, completed, "{} completes every task", config.id);
        assert_eq!(lit, cleared, "{} clears every chip", config.id);
    }
}

#[test]
fn every_voice_of_a_story_has_a_face_of_its_own() {
    let mut faces: BTreeMap<String, String> = BTreeMap::new();
    for config in stories() {
        for action in all_actions(&config) {
            let EventActionConfig::NarrativeCue(cue) = action else {
                continue;
            };
            let icon = cue
                .icon
                .as_ref()
                .unwrap_or_else(|| panic!("{}: '{}' has no portrait", config.id, cue.speaker));
            faces.insert(
                cue.speaker.clone(),
                icon.path().expect("authored as a path").to_string(),
            );
        }
    }
    let unique: BTreeSet<&String> = faces.values().collect();
    assert_eq!(
        unique.len(),
        faces.len(),
        "two voices share a face: {faces:?}"
    );
}

/// A key bound to a section that the hull does not have is a weapon that
/// never fires.
#[test]
fn every_bound_key_works_a_section_the_hull_has() {
    let catalog = ships::ship_catalog(&BaseContentAssets::from_paths());
    for config in stories() {
        let ship = player(&config);
        let SpaceshipController::Player(pilot) = &ship.controller else {
            panic!("{}: the trainer is the player's", config.id);
        };
        let ShipDesignSource::Prototype { id, .. } = &ship.design else {
            panic!("{}: the player flies a catalog design", config.id);
        };
        let hull = catalog
            .iter()
            .find(|entry| entry.id == *id)
            .expect("the design is in the catalog");
        for section in pilot.input_mapping.keys() {
            assert!(
                hull.design.sections.iter().any(|s| s.id == *section),
                "{}: '{id}' has no section '{section}'",
                config.id
            );
        }
    }
}

/// The chapters in the open world are written against generated stations,
/// like the practice levels.
#[test]
fn every_open_world_chapter_finds_its_station_where_it_is_written() {
    assert_the_havens_stand(&HAVENS, &stories(), true);
    assert_the_havens_stand(&[DEAD_HAVEN], &stories(), false);
}

/// The drone fight is a first fight: every drone section is fragile and the
/// drone's gun is a hard magazine, while every section of the trainer outlasts
/// everything both drones can fire. The numbers are the range's own; this
/// pins that they cover both whole hulls and that the arithmetic holds.
#[test]
fn the_drones_are_handicapped_and_the_trainer_cannot_be_shot_dry_of_its_gun() {
    let config = chapter(TUTORIAL_SCENARIO_ID);
    let hull_sections: BTreeSet<String> = ships::picket_section_ids().into_iter().collect();
    for (id, _, _) in DRONES {
        let drone = spawned(&config, id).unwrap_or_else(|| panic!("{id} spawns"));
        let ScenarioObjectKind::Spaceship(ship) = drone.kind else {
            panic!("{id} is a spaceship");
        };
        let ShipDesignSource::Prototype {
            section_patches, ..
        } = &ship.design
        else {
            panic!("{id} flies a catalog design with spawn patches");
        };
        let mut softened = BTreeSet::new();
        let mut magazines = Vec::new();
        for (section, patch) in section_patches {
            let health = patch
                .config
                .health
                .unwrap_or_else(|| panic!("{id}: '{section}' is not softened"));
            assert!(
                health <= DRONE_SECTION_HEALTH,
                "{id}: '{section}' is softened to {health}"
            );
            softened.insert(section.clone());
            match &patch.config.kind {
                None => {}
                Some(SectionKindPatch::Turret(turret)) => {
                    let rounds = turret
                        .ammunition
                        .and_then(AmmoCapacity::rounds)
                        .unwrap_or_else(|| panic!("{id}: '{section}' patches no magazine"));
                    magazines.push((section.clone(), rounds));
                }
                Some(other) => panic!("{id}: unexpected spawn patch {other:?}"),
            }
        }
        assert_eq!(
            softened, hull_sections,
            "{id}: every section of the hull is softened"
        );
        assert_eq!(
            magazines,
            vec![(TRAINER_GUN.to_string(), DRONE_MAGAZINE)],
            "{id}: exactly its gun carries the hard magazine"
        );
    }

    let trainer = spawned(&config, ID_TRAINER).expect("the trainer spawns");
    let ScenarioObjectKind::Spaceship(ship) = trainer.kind else {
        panic!("the trainer is a spaceship");
    };
    let armour = |section: &str| -> f32 {
        patched_health(&ship, section)
            .unwrap_or_else(|| panic!("the trainer's '{section}' is armoured"))
    };
    let catalog = ships::ship_catalog(&BaseContentAssets::from_paths());
    let sections = crate::base_content::sections::section_catalog(&BaseContentAssets::from_paths());
    let gun_prototype = catalog
        .iter()
        .find(|entry| entry.id.as_str() == ships::TRAINING_PICKET_SHIP_ID)
        .and_then(|entry| entry.design.sections.iter().find(|s| s.id == TRAINER_GUN))
        .map(|s| match &s.source {
            SectionSource::Prototype { id, .. } => id.clone(),
            other => panic!("the picket's gun is a prototype, not {other:?}"),
        })
        .expect("the picket carries the gun");
    let per_hit = sections
        .iter()
        .find(|s| s.base.id == gun_prototype)
        .and_then(|s| match &s.kind {
            SectionKind::Turret(turret) => Some(turret.bullet_damage),
            _ => None,
        })
        .expect("the gun is a turret with an authored per-hit damage");
    let worst_case = DRONES.len() as f32 * DRONE_MAGAZINE as f32 * per_hit;
    for section in &hull_sections {
        assert!(
            armour(section) > worst_case,
            "both drones' magazines ({worst_case}) cannot take the trainer's '{section}' off"
        );
    }
}
