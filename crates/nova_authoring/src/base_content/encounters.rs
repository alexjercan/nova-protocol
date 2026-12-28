//! Built-in ENCOUNTER content: what the open world may put ahead of the
//! player on a long flight.
//!
//! `content gen` serializes this builder into
//! `assets/base/encounters/base.nova`. The weights are provisional:
//! the two finds a hull can answer without a fight outweigh the ambush.

use nova_gameplay::prelude::{
    EncounterDesign, EncounterPlayerType, EncounterSpawnOverrides, EncounterType, HailJobType,
};

/// The base game's encounters.
pub(crate) fn encounter_catalog() -> Vec<EncounterDesign> {
    vec![
        EncounterDesign {
            id: "base/distress_call".into(),
            weight: 3,
            player: EncounterPlayerType::Any,
            kind: EncounterType::Hail {
                job: HailJobType::Distress,
                line: "Mayday, mayday. Our drive is dead and we are adrift. Any ship, please dock \
                       with us."
                    .to_string(),
            },
        },
        EncounterDesign {
            id: "base/supply_call".into(),
            weight: 2,
            player: EncounterPlayerType::Any,
            kind: EncounterType::Hail {
                job: HailJobType::Supply,
                line: "Any ship, please respond. We are stranded and out of supplies. Can you \
                       bring some?"
                    .to_string(),
            },
        },
        // A hull with no weapon cannot answer raiders, so it never meets them.
        EncounterDesign {
            id: "base/ambush".into(),
            weight: 2,
            player: EncounterPlayerType::Armed,
            kind: EncounterType::Ambush(EncounterSpawnOverrides::default()),
        },
        EncounterDesign {
            id: "base/derelict_find".into(),
            weight: 3,
            player: EncounterPlayerType::Any,
            kind: EncounterType::Derelict(EncounterSpawnOverrides::default()),
        },
    ]
}
