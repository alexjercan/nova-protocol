//! Built-in RESEARCH content: the base game's three tier packs and its
//! station research tree.
//!
//! `content gen` serializes this builder into
//! `assets/base/research/base.content.ron`. Each pack is a craft-only
//! Research item (`super::items`) with a recipe (`super::recipes`); its
//! design names the research tier it serves.
//!
//! The tree is one root, a spine T1 core -> T2 metallurgy -> T3 composites,
//! and branch nodes between. Every station recipe and every base section is
//! opened by exactly one node. The node order here is the row order of the
//! Research tab inside each column. Costs, times and thresholds are
//! provisional.

use std::collections::BTreeMap;

use nova_gameplay::prelude::{
    CraftTierType, ItemDesignId, RecipeDesignId, ResearchEffectType, ResearchGenerationType,
    ResearchNodeDesign, ResearchNodeDesignId, ResearchPackDesign, ResearchStatType,
};

use super::items::{ADVANCED_RESEARCH_PACK, EXPERT_RESEARCH_PACK, RESEARCH_PACK};

/// The id of the root node every station holds.
pub(crate) const T1_CORE: &str = "base/t1_core";

/// The base game's research packs, lowest tier first.
pub(crate) fn research_pack_catalog() -> Vec<ResearchPackDesign> {
    [
        (RESEARCH_PACK, CraftTierType::T1),
        (ADVANCED_RESEARCH_PACK, CraftTierType::T2),
        (EXPERT_RESEARCH_PACK, CraftTierType::T3),
    ]
    .into_iter()
    .map(|(item, tier)| ResearchPackDesign {
        item: ItemDesignId::from(item),
        tier,
    })
    .collect()
}

/// What a node opens or moves, as the builder writes it.
enum Opens {
    Tier(CraftTierType),
    Recipe(&'static str),
    Section(&'static str),
    Bonus(ResearchStatType, i32),
}

/// How a generated station holds a node, as the builder writes it.
enum Draw {
    Always(f32),
    Drawn(f32),
}

/// One node as the builder writes it: id, name, about, tier, needs, units,
/// unit seconds, packs per unit, effects and generation.
struct Node {
    id: &'static str,
    name: &'static str,
    about: &'static str,
    tier: CraftTierType,
    needs: &'static [&'static str],
    units: u32,
    unit_secs: f32,
    packs: &'static [(&'static str, u32)],
    opens: Vec<Opens>,
    draw: Draw,
}

impl Node {
    fn design(self) -> ResearchNodeDesign {
        ResearchNodeDesign {
            id: ResearchNodeDesignId::from(self.id),
            name: self.name.to_string(),
            about: self.about.to_string(),
            tier: self.tier,
            needs: self
                .needs
                .iter()
                .map(|need| ResearchNodeDesignId::from(*need))
                .collect(),
            units: self.units,
            unit_secs: self.unit_secs,
            packs: self
                .packs
                .iter()
                .map(|(item, count)| (ItemDesignId::from(*item), *count))
                .collect::<BTreeMap<_, _>>(),
            effects: self
                .opens
                .into_iter()
                .map(|opens| match opens {
                    Opens::Tier(tier) => ResearchEffectType::UnlockTier(tier),
                    Opens::Recipe(recipe) => {
                        ResearchEffectType::UnlockRecipe(RecipeDesignId::from(recipe))
                    }
                    Opens::Section(section) => ResearchEffectType::UnlockSection(section.into()),
                    Opens::Bonus(stat, percent) => ResearchEffectType::Bonus { stat, percent },
                })
                .collect(),
            generation: match self.draw {
                Draw::Always(threshold) => ResearchGenerationType::Always { threshold },
                Draw::Drawn(threshold) => ResearchGenerationType::Drawn { threshold },
            },
        }
    }
}

/// The base research tree, in row order: the T1 band, the T2 band, then the
/// T3 band, each tier node first.
pub(crate) fn research_node_catalog() -> Vec<ResearchNodeDesign> {
    use CraftTierType::{T1, T2, T3};
    use Draw::{Always, Drawn};
    use Opens::{Bonus, Recipe, Section, Tier};
    use ResearchStatType::{AmmoTime, CraftTime, RefitCost, StorageCap};
    const P1: &str = RESEARCH_PACK;
    const P2: &str = ADVANCED_RESEARCH_PACK;
    const P3: &str = EXPERT_RESEARCH_PACK;
    let nodes = vec![
        Node {
            id: T1_CORE,
            name: "T1 core",
            about: "The refined materials and the first sections. Every station holds it.",
            tier: T1,
            needs: &[],
            units: 0,
            unit_secs: 0.0,
            packs: &[],
            opens: vec![
                Tier(T1),
                Recipe("base/iron_plate"),
                Recipe("base/graphite"),
                Recipe("base/water"),
                Recipe("base/ceramic"),
                Recipe("base/silicon"),
                Section("light_hull_section"),
                Section("basic_thruster_section"),
                Section("basic_controller_section"),
                Section("pdc_kinetic_turret_section"),
                Section("docking_port_section"),
                Section("cargo_intake_section"),
                Section("mining_beam_section"),
            ],
            draw: Always(0.0),
        },
        Node {
            id: "base/twin_pdc",
            name: "Twin PDC",
            about: "The twin PDC mount.",
            tier: T1,
            needs: &[T1_CORE],
            units: 10,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Section("pdc_twin_kinetic_turret_section")],
            draw: Always(0.04),
        },
        Node {
            id: "base/torpedo_bays",
            name: "Torpedo bays",
            about: "The Serpent and Lance torpedo bays.",
            tier: T1,
            needs: &[T1_CORE],
            units: 15,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Section("torpedo_section"), Section("lance_torpedo_section")],
            draw: Always(0.08),
        },
        Node {
            id: "base/line_speed_1",
            name: "Line speed I",
            about: "Station recipes run faster in this station's Production slots.",
            tier: T1,
            needs: &[T1_CORE],
            units: 20,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Bonus(CraftTime, -10)],
            draw: Always(0.10),
        },
        Node {
            id: "base/ammo_time_1",
            name: "Ammo time I",
            about: "Ammo recipes run faster in this station's Production slots.",
            tier: T1,
            needs: &[T1_CORE],
            units: 15,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Bonus(AmmoTime, -20)],
            draw: Drawn(0.12),
        },
        Node {
            id: "base/truss_frames",
            name: "Truss frames",
            about: "The truss section.",
            tier: T1,
            needs: &[T1_CORE],
            units: 20,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Section("truss_hull_section")],
            draw: Drawn(0.20),
        },
        Node {
            id: "base/t2_metallurgy",
            name: "T2 metallurgy",
            about: "Steel and armor plate, and with them the Advanced research pack. The \
                    station reaches T2.",
            tier: T2,
            needs: &["base/twin_pdc", "base/torpedo_bays", "base/line_speed_1"],
            units: 40,
            unit_secs: 30.0,
            packs: &[(P1, 1)],
            opens: vec![
                Tier(T2),
                Recipe("base/steel"),
                Recipe("base/armor_plate"),
                Recipe("base/advanced_research_pack"),
            ],
            draw: Always(0.25),
        },
        Node {
            id: "base/pierce_pdc",
            name: "Pierce PDC",
            about: "Pierce rounds for the single and the twin PDC mount.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 10,
            unit_secs: 30.0,
            packs: &[(P1, 2), (P2, 1)],
            opens: vec![
                Section("pdc_pierce_turret_section"),
                Section("pdc_twin_pierce_turret_section"),
            ],
            draw: Drawn(0.25),
        },
        Node {
            id: "base/vector_thrust",
            name: "Vector thrust",
            about: "The vector thruster.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 10,
            unit_secs: 30.0,
            packs: &[(P1, 2), (P2, 1)],
            opens: vec![Section("vector_thruster_section")],
            draw: Drawn(0.25),
        },
        Node {
            id: "base/torpedoes",
            name: "Torpedoes",
            about: "Torpedoes, and the Dart torpedo bay.",
            tier: T2,
            needs: &["base/t2_metallurgy", "base/torpedo_bays"],
            units: 15,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![Recipe("base/torpedo"), Section("dart_torpedo_section")],
            draw: Drawn(0.27),
        },
        Node {
            id: "base/armored_hulls",
            name: "Armored hulls",
            about: "The reinforced hull and the armoured controller.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 20,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Section("reinforced_hull_section"),
                Section("armoured_controller_section"),
            ],
            draw: Always(0.30),
        },
        Node {
            id: "base/freight_hulls",
            name: "Freight hulls",
            about: "The cargo and tank hulls and the wide-gate docking port.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 20,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Section("cargo_hull_section"),
                Section("tank_hull_section"),
                Section("wide_docking_port_section"),
            ],
            draw: Always(0.30),
        },
        Node {
            id: "base/deep_mining",
            name: "Deep mining",
            about: "The wide intake and the long mining beam.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 15,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Section("wide_intake_section"),
                Section("long_mining_beam_section"),
            ],
            draw: Drawn(0.30),
        },
        Node {
            id: "base/line_speed_2",
            name: "Line speed II",
            about: "Station recipes run faster again in this station's Production slots.",
            tier: T2,
            needs: &["base/t2_metallurgy", "base/line_speed_1"],
            units: 30,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![Bonus(CraftTime, -10)],
            draw: Always(0.35),
        },
        Node {
            id: "base/refit_cost_1",
            name: "Refit cost I",
            about: "Sections cost fewer credits at this station.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 25,
            unit_secs: 30.0,
            packs: &[(P2, 1)],
            opens: vec![Bonus(RefitCost, -15)],
            draw: Drawn(0.35),
        },
        Node {
            id: "base/storage_1",
            name: "Storage I",
            about: "This station's storage holds more.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 25,
            unit_secs: 30.0,
            packs: &[(P2, 1)],
            opens: vec![Bonus(StorageCap, 25)],
            draw: Drawn(0.40),
        },
        Node {
            id: "base/t3_composites",
            name: "T3 composites",
            about: "Carbon fibre and composite, and with them the Expert research pack. The \
                    station reaches T3.",
            tier: T3,
            needs: &[
                "base/armored_hulls",
                "base/freight_hulls",
                "base/line_speed_2",
            ],
            units: 40,
            unit_secs: 45.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Tier(T3),
                Recipe("base/carbon_fibre"),
                Recipe("base/composite"),
                Recipe("base/expert_research_pack"),
            ],
            draw: Always(0.50),
        },
        Node {
            id: "base/railgun",
            name: "Railgun",
            about: "Rail slugs and the railgun lance.",
            tier: T3,
            needs: &["base/t3_composites", "base/pierce_pdc"],
            units: 20,
            unit_secs: 45.0,
            packs: &[(P2, 1), (P3, 1)],
            opens: vec![Recipe("base/rail_slug"), Section("railgun_lance_section")],
            draw: Drawn(0.50),
        },
        Node {
            id: "base/capital_thrust",
            name: "Capital thrust",
            about: "The capital thruster.",
            tier: T3,
            needs: &["base/t3_composites", "base/vector_thrust"],
            units: 20,
            unit_secs: 45.0,
            packs: &[(P2, 1), (P3, 1)],
            opens: vec![Section("capital_thruster_section")],
            draw: Drawn(0.50),
        },
        Node {
            id: "base/solar_panels",
            name: "Solar panels",
            about: "The solar panel section.",
            tier: T3,
            needs: &["base/t3_composites"],
            units: 15,
            unit_secs: 45.0,
            packs: &[(P2, 1), (P3, 1)],
            opens: vec![Section("solar_panel_section")],
            draw: Drawn(0.50),
        },
        Node {
            id: "base/ammo_time_2",
            name: "Ammo time II",
            about: "Ammo recipes run faster again in this station's Production slots.",
            tier: T3,
            needs: &["base/t3_composites", "base/ammo_time_1", "base/torpedoes"],
            units: 25,
            unit_secs: 45.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(AmmoTime, -20)],
            draw: Drawn(0.55),
        },
        Node {
            id: "base/line_speed_3",
            name: "Line speed III",
            about: "Station recipes run faster again in this station's Production slots.",
            tier: T3,
            needs: &["base/t3_composites", "base/line_speed_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P1, 1), (P2, 1), (P3, 1)],
            opens: vec![Bonus(CraftTime, -10)],
            draw: Drawn(0.60),
        },
        Node {
            id: "base/refit_cost_2",
            name: "Refit cost II",
            about: "Sections cost fewer credits again at this station.",
            tier: T3,
            needs: &["base/t3_composites", "base/refit_cost_1"],
            units: 30,
            unit_secs: 45.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(RefitCost, -15)],
            draw: Drawn(0.60),
        },
        Node {
            id: "base/heavy_railgun",
            name: "Heavy railgun",
            about: "The heavy lance.",
            tier: T3,
            needs: &["base/railgun"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P2, 1), (P3, 1)],
            opens: vec![Section("heavy_railgun_section")],
            draw: Drawn(0.60),
        },
    ];
    nodes.into_iter().map(Node::design).collect()
}
