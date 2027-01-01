//! The temporary navigation MARK every scripted scenario navigates by.
//!
//! A mark is a lit beacon, an arrival gate on the same place, and the HUD chip
//! that points at it - three objects a script raises together and takes down
//! together. Shared furniture rather than the training range's own, because
//! the range, the handbook's practice drills and the campaign's chapters all
//! send a ship to a place and want to hear when it arrives.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_scenario::prelude::*;

use super::staging::{cast::ID_TRAINER, in_beat, once};
use crate::scenario_helpers::prelude::*;

/// The beacon ink a mark is drawn in.
const MARK_COLOR: Color = Color::srgb(0.3, 0.9, 1.0);

/// How large the beacon of a mark is, by how far the ship comes to it. Near
/// beacons stand close together, and a large one would fill the view. A beacon
/// 10 km away needs its size to show at all.
///
/// The arrival gate tells them apart: the closer a mark, the tighter it is
/// flown.
fn beacon_radius(area: Meters) -> Meters {
    Meters(match area.0 {
        // One of a row, a few hundred meters apart.
        ..=60.0 => 4.0,
        // A leg of a few kilometers.
        ..=200.0 => 10.0,
        // A leg of about 10 km.
        _ => 20.0,
    })
}

/// One temporary navigation mark: a lit beacon the script puts up for one
/// beat and takes down again.
///
/// Taking it down means DESPAWN, not just dropping the HUD chip: a finished
/// mark left burning is a mark the player keeps flying to.
pub(crate) struct Mark {
    /// Scenario id, and the id the marker and despawn are addressed to.
    pub(crate) id: &'static str,
    /// What the beacon and its HUD chip read. Empty for one of a row: it is
    /// only a light, until the HUD points at it.
    pub(crate) label: &'static str,
    pub(crate) position: Meters3,
    /// Trigger volume. A hand-flown mark wants a tight one.
    pub(crate) area: Meters,
}

impl Mark {
    /// Put the mark up and point the HUD at it.
    pub(crate) fn raise(&self) -> Vec<EventActionConfig> {
        vec![self.beacon(), self.point_at()]
    }

    /// The lit beacon alone.
    pub(crate) fn beacon(&self) -> EventActionConfig {
        spawn_object(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: self.id.to_string(),
                name: if self.label.is_empty() {
                    "Marker".to_string()
                } else {
                    self.label.to_string()
                },
                position: self.position,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Beacon(BeaconConfig {
                label: self.label.to_string(),
                radius: beacon_radius(self.area),
                color: MARK_COLOR,
                area_radius: Some(self.area),
                lock_signature: None,
            }),
        })
    }

    /// Point the HUD at the beacon.
    pub(crate) fn point_at(&self) -> EventActionConfig {
        attach_objective_marker(self.id, self.label)
    }

    /// Show on the HUD that the way goes on here after the current mark.
    pub(crate) fn point_at_next(&self) -> EventActionConfig {
        EventActionConfig::ObjectiveMarkerAttach(ObjectiveMarkerAttachActionConfig::next(self.id))
    }

    /// The id of this mark's separate ARRIVAL GATE.
    pub(crate) fn gate_id(&self) -> String {
        format!("{}_gate", self.id)
    }

    /// Raise the arrival gate: a trigger volume on the mark's own place, put
    /// up in the same step as the card that names the beat. The gate, not the
    /// beacon, decides the beat, so a handler armed for it can never be spent
    /// before its card exists.
    pub(crate) fn raise_gate(&self) -> EventActionConfig {
        EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
            id: self.gate_id(),
            name: format!("{} Gate", self.label),
            position: self.position,
            rotation: Quat::IDENTITY,
            radius: self.area,
        })
    }

    /// OnEnter of this mark's arrival gate by one named ship.
    pub(crate) fn entered_by(&self, ship: &str) -> EventFilterConfig {
        entity_pair(self.gate_id(), ship)
    }

    /// Take the mark and its gate down: the chip first, then both bodies.
    pub(crate) fn clear(&self) -> Vec<EventActionConfig> {
        vec![
            detach_objective_marker(self.id),
            despawn_object(self.id),
            despawn_object(self.gate_id()),
        ]
    }
}

/// A way through a place as a row of marks. Every beacon burns from the start;
/// the HUD shows the next one and the one after it.
pub(crate) struct Trail {
    pub(crate) marks: Vec<Mark>,
    /// The variable that counts the marks the ship has passed. The level starts
    /// it at zero, and sets it to the number of marks to take them all down.
    pub(crate) passed: &'static str,
    /// The number of the task that flies along the row.
    pub(crate) beat: f64,
}

impl Trail {
    /// Every beacon and its gate, and the HUD on the first two.
    pub(crate) fn raise(&self) -> Vec<EventActionConfig> {
        self.marks
            .iter()
            .flat_map(|mark| [mark.beacon(), mark.raise_gate()])
            .chain(self.marks.first().map(Mark::point_at))
            .chain(self.marks.get(1).map(Mark::point_at_next))
            .collect()
    }

    /// The HUD goes from beacon to beacon, and a beacon that the ship has
    /// passed goes out. A ship that misses one can take the next. The last one
    /// is for the level: what it leads to differs.
    pub(crate) fn follow(&self) -> Vec<ScenarioEventConfig> {
        let mut handlers = Vec::new();
        for (index, mark) in self.marks.iter().enumerate() {
            let passed = index as f64 + 1.0;
            handlers.push(once(
                format!("{}_out", mark.id),
                EventConfig::OnUpdate,
                vec![number_greater_than(self.passed, passed - 0.5)],
                mark.clear(),
            ));
            if let Some(next) = self.marks.get(index + 1) {
                let mut on = vec![set_number(self.passed, passed), next.point_at()];
                on.extend(self.marks.get(index + 2).map(Mark::point_at_next));
                handlers.push(once(
                    format!("{}_passed", mark.id),
                    EventConfig::OnEnter,
                    vec![
                        mark.entered_by(ID_TRAINER),
                        in_beat(self.beat),
                        number_less_than(self.passed, passed - 0.5),
                    ],
                    on,
                ));
            }
        }
        handlers
    }
}
