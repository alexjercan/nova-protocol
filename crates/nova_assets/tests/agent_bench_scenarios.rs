//! The loose development scenarios must stay readable by the same loader the
//! agent bench launches through.

use std::path::PathBuf;

use nova_assets::loose::prelude::*;
use nova_scenario::prelude::{EventActionConfig, ScenarioObjectKind, ShipDesignSource};

/// Every checked-in bench fixture parses as one loose scenario and keeps the
/// id named by its file. This catches format drift before a long agent run.
#[test]
fn every_agent_bench_sandbox_is_a_loadable_loose_scenario() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (file, id) in [
        ("hunt", "bench/hunt"),
        ("range", "bench/range"),
        ("slingshot", "bench/slingshot"),
        ("arsenal", "bench/arsenal"),
        ("docking", "bench/docking"),
    ] {
        let path = root
            .join("crates/nova_bench/scenarios")
            .join(format!("{file}.nova"));
        let scenarios = read_loose_scenarios(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_eq!(scenarios.len(), 1, "{}", path.display());
        assert_eq!(scenarios[0].id, id, "{}", path.display());
        if file == "docking" {
            let hulls: Vec<_> = scenarios[0].events[0]
                .actions
                .iter()
                .filter_map(|action| {
                    let EventActionConfig::SpawnScenarioObject(object) = action else {
                        return None;
                    };
                    let ScenarioObjectKind::Spaceship(ship) = &object.kind else {
                        return None;
                    };
                    let ShipDesignSource::Inline(hull) = &ship.design else {
                        panic!("expected a typed inline hull")
                    };
                    Some((
                        ship.look.style.as_deref(),
                        hull.voice.collapse_sound.is_some(),
                    ))
                })
                .collect();
            assert_eq!(hulls, [(Some("base/industrial"), true); 2]);
        }
    }
}
