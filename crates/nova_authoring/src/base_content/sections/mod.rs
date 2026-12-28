//! Built-in section-prototype content.
//!
//! Every built-in prototype is a generic mountable module: the base fleet is
//! block-built, so no prototype here is a part cut off one named craft. A mod
//! that brings modelled craft brings their prototypes with it.
//!
//! CLADDING is not here and is not a prototype at all. A ship's skin is DERIVED
//! from the structure it wraps - see `nova_ship`'s `shell_skin` - so no id names
//! a plate and nothing places one by hand.
//!
//! One module per section family. Each owns its durability baseline, its art
//! and link-point helpers, its prototypes and its tests. This module only
//! concatenates them, and holds the checks that compare one family against
//! another.

use nova_ship::prelude::SectionConfig;

use super::assets::BaseContentAssets;

mod cargo_intake;
mod controller;
mod docking_port;
mod hull;
mod mining_beam;
mod railgun;
pub(crate) mod recipes;
mod thruster;
pub(crate) mod torpedo_bay;
mod turret;

/// The authoring-owned prototype ids a block hull mounts by name.
pub(crate) const BASIC_CONTROLLER_SECTION_ID: &str = "base/basic_controller_section";
pub(crate) const BASIC_THRUSTER_SECTION_ID: &str = "base/basic_thruster_section";
pub(crate) const DOCKING_PORT_SECTION_ID: &str = "base/docking_port_section";
pub(crate) const LIGHT_HULL_SECTION_ID: &str = "base/light_hull_section";
pub(crate) const PDC_KINETIC_TURRET_SECTION_ID: &str = "base/pdc_kinetic_turret_section";
pub(crate) const PDC_PIERCE_TURRET_SECTION_ID: &str = "base/pdc_pierce_turret_section";
pub(crate) const RAILGUN_LANCE_SECTION_ID: &str = "base/railgun_lance_section";
pub(crate) const REINFORCED_HULL_SECTION_ID: &str = "base/reinforced_hull_section";
pub(crate) const TORPEDO_SECTION_ID: &str = "base/torpedo_section";

pub(crate) use cargo_intake::CARGO_INTAKE_SECTION_ID;
pub(crate) use hull::{CARGO_HULL_SECTION_ID, SOLAR_PANEL_SECTION_ID, TANK_HULL_SECTION_ID};
pub(crate) use mining_beam::MINING_BEAM_SECTION_ID;
pub(crate) use thruster::VECTOR_THRUSTER_SECTION_ID;

/// Complete built-in prototype catalog in stable generated-content order.
pub(crate) fn section_catalog(assets: &BaseContentAssets) -> Vec<SectionConfig> {
    [
        hull::prototypes(assets),
        thruster::prototypes(assets),
        controller::prototypes(assets),
        turret::prototypes(assets),
        torpedo_bay::prototypes(assets),
        railgun::prototypes(assets),
        docking_port::prototypes(assets),
        cargo_intake::prototypes(assets),
        mining_beam::prototypes(assets),
    ]
    .concat()
}

#[cfg(test)]
mod durability_tests {
    use super::{
        controller::CONTROLLER_BASE_HEALTH, thruster::THRUSTER_BASE_HEALTH,
        torpedo_bay::TORPEDO_BASE_HEALTH, turret::TURRET_BASE_HEALTH,
    };

    /// "Variable damage by section type" as a checked invariant: section TYPE
    /// must drive durability, not sit at a uniform value. If someone flattens
    /// the baselines back to one number this fails, catching a silent
    /// regression of the feature.
    #[test]
    fn section_type_durability_ordering_holds() {
        // Thrusters take MORE damage than the baseline (fragile); turrets take
        // LESS (armored). The strict inequalities are the feature. Const
        // blocks so a flattening regression fails at COMPILE time; a const
        // panic cannot format values, so the messages name the constants.
        const {
            assert!(
                THRUSTER_BASE_HEALTH < CONTROLLER_BASE_HEALTH,
                "a thruster must be more fragile than the mid baseline \
                 (THRUSTER_BASE_HEALTH vs CONTROLLER_BASE_HEALTH)"
            );
        }
        const {
            assert!(
                CONTROLLER_BASE_HEALTH < TURRET_BASE_HEALTH,
                "a turret must be tougher than the mid baseline \
                 (CONTROLLER_BASE_HEALTH vs TURRET_BASE_HEALTH)"
            );
        }
        // The controller core and the torpedo bay share the mid baseline.
        assert_eq!(CONTROLLER_BASE_HEALTH, TORPEDO_BASE_HEALTH);
    }
}

#[cfg(test)]
mod range_tests {
    use nova_events::prelude::*;
    use nova_ship::prelude::{SectionKind, AI_FIRE_RANGE_FACTOR, AI_STANDOFF_OUTER_EDGE};

    use super::*;

    /// Every authored gun must reach the far edge of the orbit band its own
    /// AI flies, or the ship engages correctly and never pulls the trigger -
    /// no error, no warning, just silence. Reach is
    /// `muzzle_speed * projectile_lifetime` (a turret has no range field),
    /// and the AI fires inside `AI_FIRE_RANGE_FACTOR` of it, so this is the
    /// standing constraint on any lifetime edit - including the shorter
    /// lifetime the 1,000 m/s guns carry and the longer one the 600 m/s guns
    /// need to compensate.
    #[test]
    fn every_authored_turret_reaches_past_the_standoff_band() {
        let assets = BaseContentAssets::from_paths();
        let turrets: Vec<(String, Meters)> = section_catalog(&assets)
            .into_iter()
            .filter_map(|section| match section.kind {
                SectionKind::Turret(turret) => Some((
                    section.base.id,
                    turret.muzzle_speed.over(turret.projectile_lifetime) * AI_FIRE_RANGE_FACTOR,
                )),
                _ => None,
            })
            .collect();
        assert!(!turrets.is_empty(), "the catalog carries turrets");
        for (id, gate) in turrets {
            // The standoff band is engine-side AI tuning, so the authored
            // reach crosses to meet it.
            assert!(
                gate.to_engine() > AI_STANDOFF_OUTER_EDGE,
                "'{id}' fires out to {:.0} m but the standoff band reaches \
                 {:.0} m - a ship carrying it would orbit outside its own \
                 reach and never fire",
                gate.get(),
                Meters::from_engine(AI_STANDOFF_OUTER_EDGE).get()
            );
        }
    }
}

#[cfg(test)]
mod ordnance_tests {
    use bevy::platform::collections::HashMap;
    use nova_events::prelude::*;
    use nova_ship::prelude::{SectionKind, TorpedoSectionConfig, TorpedoTypeConfig};

    use super::*;

    /// Every torpedo bay in the catalog, as `(id, config)`.
    fn bays(assets: &BaseContentAssets) -> Vec<(String, TorpedoSectionConfig)> {
        section_catalog(assets)
            .into_iter()
            .filter_map(|section| match section.kind {
                SectionKind::Torpedo(bay) => Some((section.base.id, bay)),
                _ => None,
            })
            .collect()
    }

    /// The format break, pinned to the shipped catalog: a bay now AUTHORS its
    /// blast in meters, and the engine still receives the world-unit radius it
    /// received when the same bay authored `blast_radius: 30`. If a conversion
    /// is ever added, doubled, or dropped between the file and the collider,
    /// this is the assertion that fails.
    #[test]
    fn an_authored_three_hundred_meter_blast_reaches_the_engine_as_thirty_units() {
        let assets = BaseContentAssets::from_paths();
        let bays = bays(&assets);
        assert!(!bays.is_empty(), "the catalog carries torpedo bays");

        let (id, bay) = bays
            .iter()
            .find(|(id, _)| id == super::TORPEDO_SECTION_ID)
            .expect("the standard assault bay ships in the catalog");
        assert_eq!(
            bay.blast_radius,
            Meters(300.0),
            "'{id}' authors its blast in meters"
        );
        assert_eq!(
            bay.blast_radius.to_engine(),
            30.0,
            "'{id}' hands the engine the radius it held before the break"
        );
    }

    /// The two assault types deal the same blast damage and differ only in
    /// evasion. A type decides how the ordnance FLIES and nothing else, so any
    /// second
    /// difference between the two bays is a balance change nobody asked for -
    /// and a difference in blast, reach or magazine would quietly turn the
    /// choice into a straight upgrade.
    ///
    /// `max_speed` is deliberately NOT in the list below: it lives on the type
    /// now and is the evasive type's price (see `sections::torpedo_bay`). It
    /// is how the ordnance flies, which is exactly what a type is allowed to
    /// change.
    ///
    /// Checked over every pair of bays sharing a `blast_damage`, so the
    /// semantic cargo-B pods are graded next to their own `_lance` twin the
    /// same way the standalone bays are, and a third type inherits the rule.
    #[test]
    fn torpedo_types_differ_only_in_how_the_ordnance_flies() {
        let assets = BaseContentAssets::from_paths();
        let bays = bays(&assets);
        assert!(!bays.is_empty(), "the catalog carries torpedo bays");

        let mut pairs = 0usize;
        for (id, bay) in &bays {
            for (other_id, other) in &bays {
                if id >= other_id || bay.blast_damage != other.blast_damage {
                    continue;
                }
                pairs += 1;
                let stats = |bay: &TorpedoSectionConfig| {
                    (
                        bay.blast_damage,
                        bay.blast_radius,
                        bay.linear_damping,
                        bay.nav_constant,
                        bay.projectile_lifetime,
                        bay.projectile_health,
                        bay.fire_rate,
                        bay.ammunition,
                        bay.reload
                            .batch()
                            .map(|reload| (reload.delay, reload.amount)),
                    )
                };
                assert_eq!(
                    stats(bay),
                    stats(other),
                    "'{id}' and '{other_id}' load different torpedo types, so \
                     everything else about them must be identical"
                );
            }
        }
        assert!(pairs > 0, "the catalog carries bays to compare");
    }

    /// A type is a NAME plus a look plus a flight, and all three have to agree
    /// across the catalog: one name must always mean the same ordnance, and two
    /// names must always be tellable apart in flight. Otherwise "which torpedo
    /// is that" has no answer a player can read, which is the whole reason the
    /// type carries a tint at all.
    #[test]
    fn every_torpedo_type_is_one_thing_and_looks_unlike_the_others() {
        let assets = BaseContentAssets::from_paths();
        let mut types: HashMap<String, (TorpedoTypeConfig, String)> = HashMap::new();
        for (id, bay) in bays(&assets) {
            let torpedo_type = bay.torpedo_type;
            if let Some((known, known_id)) = types.get(&torpedo_type.name) {
                assert_eq!(
                    known, &torpedo_type,
                    "'{id}' and '{known_id}' both load a '{}' but authored it \
                     differently",
                    torpedo_type.name
                );
                continue;
            }
            types.insert(torpedo_type.name.clone(), (torpedo_type, id));
        }
        assert!(
            types.len() >= 2,
            "the catalog must offer a CHOICE of torpedo type, got {:?}",
            types.keys().collect::<Vec<_>>()
        );
        let listed: Vec<_> = types.values().collect();
        for (index, (torpedo_type, id)) in listed.iter().enumerate() {
            for (other, other_id) in &listed[index + 1..] {
                assert_ne!(
                    torpedo_type.tint, other.tint,
                    "'{}' ({id}) and '{}' ({other_id}) fly in the same colour, \
                     so nothing in the frame says which one is inbound",
                    torpedo_type.name, other.name
                );
            }
        }
    }
}

#[cfg(test)]
mod ammunition_tests {
    use nova_ship::prelude::{SectionKind, SectionReloadConfig, TurretJoint};

    use super::*;

    /// Point-defense rounds one WEAVING torpedo costs a mount to stop, measured
    /// by `point_defense_cost_tests` (nova_ship, torpedo projectile) against the
    /// real lead solve and the real fire-alignment gate across the shipped
    /// 1,500 m envelope. A straight torpedo costs 116; the terminal weave is what
    /// makes it 369, and that tripling is why the bay's reload rate had to be
    /// re-derived rather than restored to what it was before the weave.
    const ROUNDS_PER_WEAVING_INTERCEPT: f32 = 369.0;

    /// Rounds per second when every returned batch is fired immediately: one
    /// idle delay plus the time needed to spend that batch.
    fn sustained_per_second(_capacity: u32, spend_rate: f32, reload: &SectionReloadConfig) -> f32 {
        let amount = reload.amount as f32;
        let batch_fire_time = reload.amount.saturating_sub(1) as f32 / spend_rate;
        amount / (reload.delay + batch_fire_time)
    }

    /// Every muzzle in a turret's joint tree, summed: the rate the mount
    /// actually spends its magazine at.
    fn tree_fire_rate(joint: &TurretJoint) -> f32 {
        joint.muzzle.as_ref().map_or(0.0, |muzzle| muzzle.fire_rate)
            + joint.children.iter().map(tree_fire_rate).sum::<f32>()
    }

    /// Every magazine needs a reload batch: the batch is the only way the
    /// ship's inventory reserve reaches the magazine, so a magazine with no
    /// reload cannot use the ammunition its ship carries. Unlimited
    /// (`ammunition: AmmoCapacity::Unlimited`) is a separate, deliberate
    /// authoring choice and is not what this grades.
    #[test]
    fn every_authored_magazine_refills() {
        let assets = BaseContentAssets::from_paths();
        let mut graded = 0;
        for section in section_catalog(&assets) {
            let (capacity, reload) = match &section.kind {
                SectionKind::Turret(turret) => (turret.ammunition, turret.reload),
                SectionKind::Torpedo(bay) => (bay.ammunition, bay.reload),
                SectionKind::Railgun(lance) => (lance.ammunition, lance.reload),
                _ => continue,
            };
            let Some(capacity) = capacity.rounds() else {
                continue;
            };
            graded += 1;
            assert!(
                reload.batch().is_some(),
                "'{}' carries {capacity} rounds and no reload - its ship's \
                 ammunition reserve can never refill it",
                section.base.id
            );
        }
        assert!(graded > 0, "the catalog carries weapons with magazines");
    }

    /// No torpedo bay may out-supply the point defense meant to answer it.
    ///
    /// The exchange is meant to be decided by SATURATION - more bays than the
    /// defender has mounts, spent in one burst - and never by patience. A bay
    /// that regrows torpedoes faster than a mount sustains intercepts wins by
    /// waiting, whatever else is tuned. One bay against one mount is the
    /// scale-free form of that: it says exactly what two bays against two
    /// mounts says.
    ///
    /// Graded against the BEST mount in the catalog, since that is the point
    /// defense a defender would choose to carry. Every input is read from the
    /// authored catalog, so a change to a PDC's magazine, fire rate or reload
    /// re-derives the ceiling here instead of silently moving it.
    #[test]
    fn no_torpedo_bay_out_sustains_a_point_defense_mount() {
        let assets = BaseContentAssets::from_paths();
        let catalog = section_catalog(&assets);

        let best_mount = catalog
            .iter()
            .filter_map(|section| {
                let SectionKind::Turret(turret) = &section.kind else {
                    return None;
                };
                let rounds = sustained_per_second(
                    turret.ammunition.rounds()?,
                    tree_fire_rate(&turret.root),
                    &turret.reload.batch()?,
                );
                Some((
                    section.base.id.as_str(),
                    rounds / ROUNDS_PER_WEAVING_INTERCEPT,
                ))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("the catalog carries point-defense mounts");

        let mut graded = 0;
        for section in &catalog {
            let SectionKind::Torpedo(bay) = &section.kind else {
                continue;
            };
            // Unlimited authoring or testing bays have no sustained reload
            // cadence to grade here.
            let (Some(capacity), Some(reload)) = (bay.ammunition.rounds(), bay.reload.batch())
            else {
                continue;
            };
            graded += 1;
            let launches = sustained_per_second(capacity, bay.fire_rate, &reload);
            assert!(
                launches < best_mount.1,
                "'{}' sustains {launches:.3} torpedoes/s but '{}' - the best \
                 mount in the catalog - only answers {:.3}/s at \
                 {ROUNDS_PER_WEAVING_INTERCEPT:.0} rounds an intercept, so the \
                 attacker wins by waiting instead of by saturating",
                section.base.id,
                best_mount.0,
                best_mount.1,
            );
        }
        assert!(
            graded > 0,
            "the catalog carries torpedo bays with magazines"
        );
    }
}

#[cfg(test)]
mod recipe_tests {
    use nova_gameplay::prelude::{
        section_strip_parts_at, GameRecipes, GameSalvageConsts, ItemDesignId,
    };

    use super::*;

    /// A whole light hull, basic thruster or mining beam gives back one part
    /// where its yield alone gives none. Every other base section keeps no
    /// part and returns what its yield gives.
    #[test]
    fn only_four_base_sections_keep_a_part_their_yield_rounds_away() {
        let kept = [
            ("base/light_hull_section", "base/Panel"),
            ("base/basic_thruster_section", "base/Nozzle"),
            ("base/mining_beam_section", "base/Capacitor"),
            ("base/long_mining_beam_section", "base/Capacitor"),
        ];
        let recipes = GameRecipes::new(recipes::assembly_recipes());
        let salvage = GameSalvageConsts::default();
        let mut found = 0;
        for section in section_catalog(&BaseContentAssets::from_paths()) {
            let id = section.base.id.as_str();
            let recipe = recipes
                .section_recipe(id)
                .expect("every base prototype has an assembly recipe");
            let yield_ = section
                .base
                .strip_yield
                .unwrap_or(salvage.0.default_strip_yield as f32);
            let refund = |keep| {
                section_strip_parts_at(&recipe.inputs, yield_, keep, 1.0)
                    .map(|(item, count)| (item.clone(), count))
                    .collect::<Vec<_>>()
            };
            let by_yield = refund(None);
            match kept.iter().find(|(kept, _)| *kept == id) {
                Some((_, part)) => {
                    assert!(by_yield.is_empty(), "'{id}': {by_yield:?}");
                    assert_eq!(
                        refund(section.base.strip_keep.as_ref()),
                        [(ItemDesignId::from(*part), 1)],
                        "'{id}'"
                    );
                    found += 1;
                }
                None => {
                    assert_eq!(section.base.strip_keep, None, "'{id}'");
                    assert_eq!(refund(section.base.strip_keep.as_ref()), by_yield, "'{id}'");
                }
            }
        }
        assert_eq!(found, kept.len());
    }
}
