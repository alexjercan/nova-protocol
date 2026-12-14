//! Built-in RESEARCH content: the base game's three tier packs and its
//! station research tree.
//!
//! `content gen` serializes this builder into
//! `assets/base/research/base.content.ron`. Each pack is a craft-only
//! Research item (`super::items`) with a recipe (`super::recipes`); its
//! design names the research tier it serves.
//!
//! The tree is one root, a spine T1 core -> T2 metallurgy -> T3 composites,
//! and branch nodes between. T2 metallurgy and T3 composites mark the first
//! nodes of the T2 and T3 research tiers: every other node of a tier needs
//! its marker, and a marker needs only lower tiers. A marker moves no
//! station's tier, which comes from the station's advancement. Every base
//! section is opened by exactly one node. A station crafts every recipe at
//! or below its own tier; a node that opens a recipe lets the player's hulls
//! craft it on board, docked or not, opens it at every station the player
//! owns, whatever that station's tier, and opens it at a station that holds
//! the node. Without it the recipe runs at a station that crafts it, for its
//! station fee. T2 metallurgy opens the Advanced research pack and T3
//! composites the Expert one. Medkits and Basic research packs need no
//! node, and run on board from the start. The III+
//! nodes repeat: the player researches each level again, at 5 more units a
//! level. The node order here is the row order of the Research tab inside
//! each column. Costs, times and thresholds are provisional.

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
    /// A section, once the holder also holds the second node.
    SectionWith(&'static str, &'static str),
    Bonus(ResearchStatType, i32),
    Approach(ResearchStatType, u32),
    Salvage(u32),
}

/// How a generated station holds a node, as the builder writes it.
enum Draw {
    Always(f32),
    Drawn(f32),
}

/// One node as the builder writes it: id, name, about, tier, needs, units,
/// unit seconds, packs per unit, effects, whether it repeats and
/// generation.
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
    repeats: bool,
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
                    Opens::Tier(tier) => ResearchEffectType::ResearchTier(tier),
                    Opens::Recipe(recipe) => {
                        ResearchEffectType::UnlockRecipe(RecipeDesignId::from(recipe))
                    }
                    Opens::Section(section) => ResearchEffectType::UnlockSection(section.into()),
                    Opens::SectionWith(section, with) => ResearchEffectType::UnlockSectionWith {
                        section: section.into(),
                        with: ResearchNodeDesignId::from(with),
                    },
                    Opens::Bonus(stat, percent) => ResearchEffectType::Bonus { stat, percent },
                    Opens::Approach(stat, percent) => {
                        ResearchEffectType::Approach { stat, percent }
                    }
                    Opens::Salvage(percent) => ResearchEffectType::SalvageRecovery { percent },
                })
                .collect(),
            repeats: self.repeats,
            generation: match self.draw {
                Draw::Always(threshold) => ResearchGenerationType::Always { threshold },
                Draw::Drawn(threshold) => ResearchGenerationType::Drawn { threshold },
            },
        }
    }
}

/// The base research tree, in row order: the T1 tier, the T2 tier, then the
/// T3 tier.
pub(crate) fn research_node_catalog() -> Vec<ResearchNodeDesign> {
    use CraftTierType::{T1, T2, T3};
    use Draw::{Always, Drawn};
    use Opens::{Approach, Bonus, Recipe, Salvage, Section, SectionWith, Tier};
    use ResearchStatType::{AmmoTime, CraftTime, RailRecoil, RailReload, ResearchTime, StorageCap};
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
                Section("light_hull_section"),
                Section("basic_thruster_section"),
                Section("basic_controller_section"),
                Section("docking_port_section"),
                Section("cargo_intake_section"),
            ],
            repeats: false,
            draw: Always(0.0),
        },
        // The T1 crafting and first-weapon nodes are Always at 0, as the
        // root is: every generated station builds the single PDC and the
        // mining beam and runs these recipes, and the generator's
        // universal research keeps a turret.
        Node {
            id: "base/pdc_ammo",
            name: "Point Defence",
            about: "The single PDC mount, and PDC rounds crafted on your ship. Firing and \
                    reloading a mounted PDC need no research.",
            tier: T1,
            needs: &[T1_CORE],
            units: 8,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![
                Recipe("base/pdc_round"),
                Section("pdc_kinetic_turret_section"),
            ],
            repeats: false,
            draw: Always(0.0),
        },
        Node {
            id: "base/structural_parts",
            name: "Structural parts",
            about: "Frames and panels crafted on your ship.",
            tier: T1,
            needs: &[T1_CORE],
            units: 8,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/frame"), Recipe("base/panel")],
            repeats: false,
            draw: Always(0.0),
        },
        Node {
            id: "base/gear_parts",
            name: "Gear parts",
            about: "Mechanisms and nozzles crafted on your ship.",
            tier: T1,
            needs: &[T1_CORE],
            units: 10,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/mechanism"), Recipe("base/nozzle")],
            repeats: false,
            draw: Always(0.0),
        },
        Node {
            id: "base/electronics",
            name: "Electronics",
            about: "Circuits and capacitors crafted on your ship.",
            tier: T1,
            needs: &["base/structural_parts", "base/gear_parts"],
            units: 12,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/circuit"), Recipe("base/capacitor")],
            repeats: false,
            draw: Always(0.0),
        },
        Node {
            id: "base/mining_beam",
            name: "Mining Beam",
            about: "The mining beam mount. A mounted beam mines with no research.",
            tier: T1,
            needs: &["base/electronics"],
            units: 10,
            unit_secs: 25.0,
            packs: &[(P1, 1)],
            opens: vec![Section("mining_beam_section")],
            repeats: false,
            draw: Always(0.0),
        },
        Node {
            id: "base/hull_repair",
            name: "Hull Repair",
            about: "Hull plates and repair kits crafted on your ship.",
            tier: T1,
            needs: &["base/structural_parts"],
            units: 10,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/hull_plate"), Recipe("base/repair_kit")],
            repeats: false,
            draw: Always(0.0),
        },
        Node {
            id: "base/twin_pdc",
            name: "Twin PDC",
            about: "The twin PDC mount.",
            tier: T1,
            needs: &["base/pdc_ammo"],
            units: 10,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Section("pdc_twin_kinetic_turret_section")],
            repeats: false,
            draw: Always(0.04),
        },
        Node {
            id: "base/line_speed_1",
            name: "Craft Speed I",
            about: "Every recipe runs faster in Production slots.",
            tier: T1,
            needs: &[T1_CORE],
            units: 20,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Bonus(CraftTime, -10)],
            repeats: false,
            draw: Always(0.10),
        },
        Node {
            id: "base/research_speed_1",
            name: "Research Speed I",
            about: "Each unit of the player's research takes a tenth less time.",
            tier: T1,
            needs: &[T1_CORE],
            units: 20,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Bonus(ResearchTime, -10)],
            repeats: false,
            draw: Always(0.10),
        },
        // Keep all three authored AmmoTime titles and descriptions stable for
        // saved catalog digests. ResearchNodeDesign provides the live copy.
        Node {
            id: "base/ammo_time_1",
            name: "Ammo time I",
            about: "Ammo recipes run faster in Production slots.",
            tier: T1,
            needs: &["base/pdc_ammo"],
            units: 15,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Bonus(AmmoTime, -20)],
            repeats: false,
            draw: Drawn(0.12),
        },
        Node {
            id: "base/truss_frames",
            name: "Truss frames",
            about: "The truss section.",
            tier: T1,
            needs: &["base/structural_parts"],
            units: 20,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Section("truss_hull_section")],
            repeats: false,
            draw: Drawn(0.20),
        },
        // Steel is T1 research that opens a T2 recipe in the Production of
        // every station the player owns, T1 stations too, so T2 metallurgy,
        // which needs it, needs no T2 station. The player's Craft list does
        // not gain it: a station crafts there by its own tier and research.
        Node {
            id: "base/steel_smelting",
            name: "Steel",
            about: "Steel made in Production at every station you own, below T2 too.",
            tier: T1,
            needs: &[T1_CORE],
            units: 15,
            unit_secs: 25.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/steel")],
            repeats: false,
            draw: Always(0.25),
        },
        Node {
            id: "base/t2_metallurgy",
            name: "T2 metallurgy",
            about: "The first T2 research. Advanced research packs made in Production at every \
                    station you own, below T2 too.",
            tier: T2,
            needs: &["base/steel_smelting", "base/electronics"],
            units: 40,
            unit_secs: 30.0,
            packs: &[(P1, 1)],
            opens: vec![Tier(T2), Recipe("base/advanced_research_pack")],
            repeats: false,
            draw: Always(0.25),
        },
        // After T2 metallurgy, which holds Steel: Steel stays the plate's
        // recipe input.
        Node {
            id: "base/armor_plating",
            name: "Armor plate",
            about: "Armor plate made in Production at every station you own, below T2 too.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 15,
            unit_secs: 25.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/armor_plate")],
            repeats: false,
            draw: Always(0.25),
        },
        Node {
            id: "base/pierce_pdc",
            name: "Pierce PDC",
            about: "Pierce rounds for the single PDC mount, and for the twin mount once \
                    Twin PDC is also done, in either order.",
            tier: T2,
            needs: &["base/t2_metallurgy", "base/pdc_ammo"],
            units: 10,
            unit_secs: 30.0,
            packs: &[(P1, 2), (P2, 1)],
            opens: vec![
                Section("pdc_pierce_turret_section"),
                SectionWith("pdc_twin_pierce_turret_section", "base/twin_pdc"),
            ],
            repeats: false,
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
            repeats: false,
            draw: Drawn(0.25),
        },
        Node {
            id: "base/torpedo_bays",
            name: "Torpedo bays",
            about: "The Serpent and Lance torpedo bays, and torpedoes made in Production at \
                    every station you own, below T2 too.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 20,
            unit_secs: 35.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Section("torpedo_section"),
                Section("lance_torpedo_section"),
                Recipe("base/torpedo"),
            ],
            repeats: false,
            draw: Always(0.25),
        },
        // Carbon fibre and Composite open T3 recipes from the T2 tier, in the
        // Production of every station the player owns; T3 composites needs
        // them, so they are Always at the T3 floor.
        Node {
            id: "base/carbon_fibre_making",
            name: "Carbon fibre",
            about: "Carbon fibre made in Production at every station you own, below T3 too.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 15,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![Recipe("base/carbon_fibre")],
            repeats: false,
            draw: Always(0.50),
        },
        Node {
            id: "base/composite_making",
            name: "Composite",
            about: "Composite made in Production at every station you own, below T3 too.",
            tier: T2,
            needs: &["base/carbon_fibre_making"],
            units: 20,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![Recipe("base/composite")],
            repeats: false,
            draw: Always(0.50),
        },
        Node {
            id: "base/armored_hulls",
            name: "Armored hulls",
            about: "The reinforced hull and the armoured controller.",
            tier: T2,
            needs: &["base/armor_plating"],
            units: 20,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Section("reinforced_hull_section"),
                Section("armoured_controller_section"),
            ],
            repeats: false,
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
            repeats: false,
            draw: Always(0.30),
        },
        Node {
            id: "base/deep_mining",
            name: "Deep mining",
            about: "The wide intake and the long mining beam.",
            tier: T2,
            needs: &["base/t2_metallurgy", "base/mining_beam"],
            units: 15,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Section("wide_intake_section"),
                Section("long_mining_beam_section"),
            ],
            repeats: false,
            draw: Drawn(0.30),
        },
        Node {
            id: "base/line_speed_2",
            name: "Craft Speed II",
            about: "Every recipe runs faster again in Production slots.",
            tier: T2,
            needs: &["base/t2_metallurgy", "base/line_speed_1"],
            units: 30,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![Bonus(CraftTime, -10)],
            repeats: false,
            draw: Always(0.35),
        },
        Node {
            id: "base/research_speed_2",
            name: "Research Speed II",
            about: "Each unit of the player's research takes a tenth less time again.",
            tier: T2,
            needs: &["base/t2_metallurgy", "base/research_speed_1"],
            units: 25,
            unit_secs: 30.0,
            packs: &[(P2, 1)],
            opens: vec![Bonus(ResearchTime, -10)],
            repeats: false,
            draw: Always(0.35),
        },
        Node {
            id: "base/refit_cost_1",
            name: "Salvage Recovery I",
            about: "A wreck Strip recovers a tenth of the parts it would lose.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 25,
            unit_secs: 30.0,
            packs: &[(P2, 1)],
            opens: vec![Salvage(10)],
            repeats: false,
            draw: Drawn(0.35),
        },
        Node {
            id: "base/storage_1",
            name: "Storage I",
            about: "Adds 25% of base Storage capacity at every station you own.",
            tier: T2,
            needs: &["base/t2_metallurgy"],
            units: 25,
            unit_secs: 30.0,
            packs: &[(P2, 1)],
            opens: vec![Bonus(StorageCap, 25)],
            repeats: false,
            draw: Drawn(0.40),
        },
        Node {
            id: "base/t3_composites",
            name: "T3 composites",
            about: "The first T3 research. Expert research packs made in Production at every \
                    station you own, below T3 too.",
            tier: T3,
            needs: &["base/composite_making"],
            units: 40,
            unit_secs: 45.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![Tier(T3), Recipe("base/expert_research_pack")],
            repeats: false,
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
            repeats: false,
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
            repeats: false,
            draw: Drawn(0.50),
        },
        Node {
            id: "base/capital_hulls",
            name: "Capital hulls",
            about: "The Capital Bulkhead: reinforced plate at half again the integrity and mass.",
            tier: T3,
            needs: &["base/capital_thrust"],
            units: 25,
            unit_secs: 48.0,
            packs: &[(P2, 1), (P3, 1)],
            opens: vec![Section("capital_bulkhead_section")],
            repeats: false,
            draw: Drawn(0.60),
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
            repeats: false,
            draw: Drawn(0.50),
        },
        Node {
            id: "base/ammo_time_2",
            name: "Ammo time II",
            about: "Ammo recipes run faster again in Production slots.",
            tier: T3,
            needs: &["base/t3_composites", "base/ammo_time_1"],
            units: 25,
            unit_secs: 45.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(AmmoTime, -20)],
            repeats: false,
            draw: Drawn(0.55),
        },
        Node {
            id: "base/line_speed_3",
            name: "Craft Speed III+",
            about: "Each level closes a tenth of the gap to the 40% floor of recipe time in \
                    Production slots.",
            tier: T3,
            needs: &["base/t3_composites", "base/line_speed_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P1, 1), (P2, 1), (P3, 1)],
            opens: vec![Approach(CraftTime, 10)],
            repeats: true,
            draw: Drawn(0.60),
        },
        Node {
            id: "base/refit_cost_2",
            name: "Salvage Recovery II",
            about: "A wreck Strip recovers a tenth of the parts Salvage Recovery I leaves lost.",
            tier: T3,
            needs: &["base/t3_composites", "base/refit_cost_1"],
            units: 30,
            unit_secs: 45.0,
            packs: &[(P3, 1)],
            opens: vec![Salvage(10)],
            repeats: false,
            draw: Drawn(0.60),
        },
        // The repeating T3 nodes and the storage line. A level past the
        // first takes 5 more units, so its packs and time rise with it.
        Node {
            id: "base/research_speed_3",
            name: "Research Speed III+",
            about: "Each level closes a twentieth of the gap to the 50% floor of the \
                    player's research unit time.",
            tier: T3,
            needs: &["base/t3_composites", "base/research_speed_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P3, 1)],
            opens: vec![Approach(ResearchTime, 5)],
            repeats: true,
            draw: Drawn(0.60),
        },
        Node {
            id: "base/salvage_recovery_3",
            name: "Salvage Recovery III+",
            about: "Each level of it makes a wreck Strip recover a twentieth of the parts the \
                    levels before leave lost.",
            tier: T3,
            needs: &["base/refit_cost_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P3, 1)],
            opens: vec![Salvage(5)],
            repeats: true,
            draw: Drawn(0.60),
        },
        Node {
            id: "base/ammo_time_3",
            name: "Ammo time III+",
            about: "Each level closes a twentieth of the gap to the 40% floor of ammo recipe \
                    time in Production slots.",
            tier: T3,
            needs: &["base/ammo_time_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P3, 1)],
            opens: vec![Approach(AmmoTime, 5)],
            repeats: true,
            draw: Drawn(0.60),
        },
        Node {
            id: "base/storage_2",
            name: "Storage II",
            about: "Adds another 25% of base Storage capacity at every station you own.",
            tier: T3,
            needs: &["base/t3_composites", "base/storage_1"],
            units: 25,
            unit_secs: 45.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(StorageCap, 25)],
            repeats: false,
            draw: Drawn(0.55),
        },
        Node {
            id: "base/storage_3",
            name: "Storage III+",
            about: "Each level adds 5% of base Storage capacity at every station you own.",
            tier: T3,
            needs: &["base/storage_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(StorageCap, 5)],
            repeats: true,
            draw: Drawn(0.60),
        },
        Node {
            id: "base/torpedo_bays_2",
            name: "Torpedo Bays II",
            about: "The Dart torpedo bay. It fires the torpedoes Torpedo bays opens.",
            tier: T3,
            needs: &["base/torpedo_bays", "base/t3_composites"],
            units: 25,
            unit_secs: 48.0,
            packs: &[(P3, 1)],
            opens: vec![Section("dart_torpedo_section")],
            repeats: false,
            draw: Drawn(0.50),
        },
        Node {
            id: "base/rail_focus",
            name: "Rail focus",
            about: "Railguns on the ship you pilot kick back 25% less when they fire. The \
                    slug hits as hard as before.",
            tier: T3,
            needs: &["base/railgun"],
            units: 15,
            unit_secs: 40.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(RailRecoil, -25)],
            repeats: false,
            draw: Drawn(0.50),
        },
        Node {
            id: "base/rail_battery",
            name: "Rail battery",
            about: "Railguns on the ship you pilot take 15% less time to reload. Charge, \
                    damage and the magazine stay as they are.",
            tier: T3,
            needs: &["base/railgun"],
            units: 20,
            unit_secs: 45.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(RailReload, -15)],
            repeats: false,
            draw: Drawn(0.50),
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
            repeats: false,
            draw: Drawn(0.60),
        },
    ];
    nodes.into_iter().map(Node::design).collect()
}
