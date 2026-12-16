//! What each template has to seed.

use nova_gameplay::prelude::{GravitySettings, GravityWell};

use super::*;

/// Every template says what it is. A row with no label is a row nobody can
/// choose between.
#[test]
fn every_template_names_itself_and_says_what_it_starts() {
    for template in ScenarioTemplate::ALL {
        assert!(!template.label().is_empty());
        assert!(!template.hint().is_empty());
        assert!(!template.settings().name.is_empty());
        assert!(!template.settings().description.is_empty());
    }
}

/// The range template is the world the editor has always opened on, unchanged
/// by the picker being put in front of it.
#[test]
fn the_range_template_is_the_stock_range() {
    assert_eq!(
        ScenarioTemplate::Range
            .objects(Some(&crate::scenario::range_test_catalog()))
            .len(),
        default_world_objects(Some(&crate::scenario::range_test_catalog())).len()
    );
    assert_eq!(
        ScenarioTemplate::Range
            .script(Some(&crate::node::test_rocks()))
            .len(),
        default_script(Some(&crate::node::test_rocks())).len()
    );
}

/// The arena's rocks are SCATTERED, not authored: the whole reason the map is
/// worth starting from is that its dressing is two nodes rather than two dozen.
#[test]
fn the_arena_scatters_its_dressing_rather_than_authoring_it() {
    let objects = ScenarioTemplate::Arena.objects(None);
    let rocks = objects
        .iter()
        .filter(|object| matches!(object.kind, ScenarioObjectKind::Asteroid(_)))
        .count();
    assert_eq!(
        rocks, 0,
        "every rock is scattered; the landmark is a planet"
    );

    let scatters: usize = ScenarioTemplate::Arena
        .script(Some(&crate::node::test_rocks()))
        .iter()
        .flat_map(|event| event.actions.iter())
        .filter(|action| matches!(action, EventActionConfig::ScatterObjects(_)))
        .count();
    assert_eq!(scatters, ARENA_RINGS.len(), "one action per ring of rock");
}

/// Every zero-velocity rock in an arena ring must start outside the planet's
/// pull, including the outermost rock mesh, not just its nominal radius.
#[test]
fn the_arena_rock_rings_clear_the_planet_well() {
    let planet = arena_planetoid();
    let ScenarioObjectKind::Planet(config) = &planet.kind else {
        panic!("the arena landmark must be a planet");
    };
    let well = GravityWell::from_mass(
        config.mass,
        config.body_radius().to_engine(),
        &GravitySettings::default(),
    );
    let planet_center = planet.base.position.to_engine();
    for ring in &ARENA_RINGS {
        let EventActionConfig::ScatterObjects(scatter) =
            ring_scatter(ring, &crate::node::test_rocks())
        else {
            panic!("each arena ring must scatter rocks");
        };
        let ScatterRegion::Ring {
            center,
            inner,
            outer,
            y_min,
            y_max,
        } = scatter.region
        else {
            panic!("each arena ring must stay a ring");
        };
        let relative = planet_center - center.to_engine();
        let radial = relative.x.hypot(relative.z);
        let horizontal_gap = (inner.to_engine() - radial)
            .max(radial - outer.to_engine())
            .max(0.0);
        let vertical_gap = (y_min.to_engine() - relative.y)
            .max(relative.y - y_max.to_engine())
            .max(0.0);
        let closest = horizontal_gap.hypot(vertical_gap);
        let max_radius = scatter
            .asteroid_radius
            .expect("arena rock ring has a radius range")
            .1;
        let required = well.soi_radius + max_radius.to_engine() * ASTEROID_GEOMETRIC_FACTOR_MAX;
        assert!(
            closest > required,
            "{} ring comes within {closest:.0}u of the planet, under its {required:.0}u well plus maximum rock reach",
            ring.id_prefix
        );
    }
}

/// And it lights itself. A scenario that authors no light renders black, which
/// is a map that reads as broken rather than as empty.
#[test]
fn the_arena_lights_itself() {
    let lights = ScenarioTemplate::Arena
        .objects(None)
        .iter()
        .filter(|object| matches!(object.kind, ScenarioObjectKind::Light(_)))
        .count();
    assert!(lights > 0, "the arena template authors no light at all");
}

/// The empty template seeds NOTHING - that is the whole of what it offers, and
/// a stray light or belt would make it a fourth map instead.
#[test]
fn the_empty_template_seeds_nothing() {
    assert!(ScenarioTemplate::Empty.objects(None).is_empty());
    assert!(ScenarioTemplate::Empty.script(None).is_empty());
}
