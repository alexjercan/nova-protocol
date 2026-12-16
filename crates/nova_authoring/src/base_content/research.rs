//! Built-in research nodes and their recipe unlocks.

use nova_gameplay::prelude::{
    ItemDesignId, RecipeDesignId, ResearchCostLine, ResearchEffectType, ResearchNodeDesign,
    ResearchNodeDesignId, ResearchStatType,
};
use nova_lang::ast::{BinaryOp, Expr};

use super::items::{ADVANCED_RESEARCH_PACK, EXPERT_RESEARCH_PACK, RESEARCH_PACK};

/// The id of the root node every station holds.
pub(crate) const T1_CORE: &str = "base/t1_core";

/// What a node opens or moves, as the builder writes it.
enum Opens {
    Recipe(&'static str),
    Bonus(ResearchStatType, i32),
    Approach(ResearchStatType, u32),
    Salvage(u32),
}

struct Node {
    id: &'static str,
    name: &'static str,
    about: &'static str,
    needs: &'static [&'static str],
    units: u32,
    unit_secs: f32,
    packs: &'static [(&'static str, u32)],
    opens: Vec<Opens>,
    repeats: bool,
}

impl Node {
    fn design(self) -> ResearchNodeDesign {
        let costs = if self.units == 0 {
            Vec::new()
        } else {
            self.packs
                .iter()
                .map(|(item, per_unit)| ResearchCostLine {
                    item: ItemDesignId::from(*item),
                    count: self.units * *per_unit,
                    duration_secs: self.unit_secs,
                })
                .collect()
        };
        let repeat_scale = self.repeats.then(|| Expr::Binary {
            lhs: Box::new(Expr::Number(1.0)),
            op: BinaryOp::Add,
            rhs: Box::new(Expr::Binary {
                lhs: Box::new(Expr::Number(0.5)),
                op: BinaryOp::Mul,
                rhs: Box::new(Expr::Var("level".into())),
            }),
        });
        ResearchNodeDesign {
            id: ResearchNodeDesignId::from(self.id),
            name: self.name.to_string(),
            about: self.about.to_string(),
            needs: self
                .needs
                .iter()
                .map(|need| ResearchNodeDesignId::from(*need))
                .collect(),
            costs,
            effects: self
                .opens
                .into_iter()
                .map(|opens| match opens {
                    Opens::Recipe(recipe) => {
                        ResearchEffectType::UnlockRecipe(RecipeDesignId::from(recipe))
                    }
                    Opens::Bonus(stat, percent) => ResearchEffectType::Bonus { stat, percent },
                    Opens::Approach(stat, percent) => {
                        ResearchEffectType::Approach { stat, percent }
                    }
                    Opens::Salvage(percent) => ResearchEffectType::SalvageRecovery { percent },
                })
                .collect(),
            repeats: self.repeats,
            repeat_scale,
        }
    }
}

/// The base research graph.
pub(crate) fn research_node_catalog() -> Vec<ResearchNodeDesign> {
    use Opens::{Approach, Bonus, Recipe, Salvage};
    use ResearchStatType::{AmmoTime, CraftTime, RailRecoil, RailReload, ResearchTime, StorageCap};
    const P1: &str = RESEARCH_PACK;
    const P2: &str = ADVANCED_RESEARCH_PACK;
    const P3: &str = EXPERT_RESEARCH_PACK;
    let nodes = vec![
        Node {
            id: T1_CORE,
            name: "Core engineering",
            about: "The refined materials and the first sections. Every station holds it.",
            needs: &[],
            units: 0,
            unit_secs: 0.0,
            packs: &[],
            opens: vec![
                Recipe("base/assemble_light_hull_section"),
                Recipe("base/assemble_basic_thruster_section"),
                Recipe("base/assemble_basic_controller_section"),
                Recipe("base/assemble_docking_port_section"),
                Recipe("base/assemble_cargo_intake_section"),
            ],
            repeats: false,
        },
        Node {
            id: "base/pdc_ammo",
            name: "Point Defence",
            about: "The single PDC mount, and PDC rounds crafted on your ship. Firing and \
                    reloading a mounted PDC need no research.",
            needs: &[],
            units: 8,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![
                Recipe("base/pdc_round"),
                Recipe("base/assemble_pdc_kinetic_turret_section"),
            ],
            repeats: false,
        },
        Node {
            id: "base/structural_parts",
            name: "Structural parts",
            about: "Frames and panels crafted on your ship.",
            needs: &[],
            units: 8,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/frame"), Recipe("base/panel")],
            repeats: false,
        },
        Node {
            id: "base/gear_parts",
            name: "Gear parts",
            about: "Mechanisms and nozzles crafted on your ship.",
            needs: &[],
            units: 10,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/mechanism"), Recipe("base/nozzle")],
            repeats: false,
        },
        Node {
            id: "base/electronics",
            name: "Electronics",
            about: "Circuits and capacitors crafted on your ship.",
            needs: &["base/structural_parts", "base/gear_parts"],
            units: 12,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/circuit"), Recipe("base/capacitor")],
            repeats: false,
        },
        Node {
            id: "base/mining_beam",
            name: "Mining Beam",
            about: "The mining beam mount. A mounted beam mines with no research.",
            needs: &["base/electronics"],
            units: 10,
            unit_secs: 25.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/assemble_mining_beam_section")],
            repeats: false,
        },
        Node {
            id: "base/hull_repair",
            name: "Hull Repair",
            about: "Hull plates and repair kits crafted on your ship.",
            needs: &["base/structural_parts"],
            units: 10,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/hull_plate"), Recipe("base/repair_kit")],
            repeats: false,
        },
        Node {
            id: "base/twin_pdc",
            name: "Twin PDC",
            about: "The twin PDC mount.",
            needs: &["base/pdc_ammo"],
            units: 10,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/assemble_pdc_twin_kinetic_turret_section")],
            repeats: false,
        },
        Node {
            id: "base/line_speed_1",
            name: "Craft Speed I",
            about: "Every recipe runs faster in Production slots.",
            needs: &[T1_CORE],
            units: 20,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Bonus(CraftTime, -10)],
            repeats: false,
        },
        Node {
            id: "base/research_speed_1",
            name: "Research Speed I",
            about: "Each unit of the player's research takes a tenth less time.",
            needs: &[T1_CORE],
            units: 20,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Bonus(ResearchTime, -10)],
            repeats: false,
        },
        Node {
            id: "base/ammo_time_1",
            name: "Ammo Craft Speed I",
            about: "Ammo recipes run faster in Production slots.",
            needs: &["base/pdc_ammo"],
            units: 15,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Bonus(AmmoTime, -20)],
            repeats: false,
        },
        Node {
            id: "base/truss_frames",
            name: "Truss frames",
            about: "The truss section.",
            needs: &["base/structural_parts"],
            units: 20,
            unit_secs: 20.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/assemble_truss_hull_section")],
            repeats: false,
        },
        Node {
            id: "base/steel_smelting",
            name: "Steel",
            about: "Refines iron and graphite into steel.",
            needs: &[],
            units: 15,
            unit_secs: 25.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/steel")],
            repeats: false,
        },
        Node {
            id: "base/t2_metallurgy",
            name: "Advanced metallurgy",
            about: "Advanced research packs for further research.",
            needs: &["base/steel_smelting", "base/electronics"],
            units: 40,
            unit_secs: 30.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/advanced_research_pack")],
            repeats: false,
        },
        Node {
            id: "base/armor_plating",
            name: "Armor plate",
            about: "Makes armor plate from steel.",
            needs: &["base/t2_metallurgy"],
            units: 15,
            unit_secs: 25.0,
            packs: &[(P1, 1)],
            opens: vec![Recipe("base/armor_plate")],
            repeats: false,
        },
        Node {
            id: "base/pierce_pdc",
            name: "Pierce PDC",
            about: "The single Pierce PDC mount. Combine this research with Twin PDC \
                    to research the twin Pierce mount.",
            needs: &["base/t2_metallurgy", "base/pdc_ammo"],
            units: 10,
            unit_secs: 30.0,
            packs: &[(P1, 2), (P2, 1)],
            opens: vec![Recipe("base/assemble_pdc_pierce_turret_section")],
            repeats: false,
        },
        Node {
            id: "base/twin_pierce_pdc",
            name: "Twin Pierce PDC",
            about: "The twin Pierce PDC mount.",
            needs: &["base/pierce_pdc", "base/twin_pdc"],
            units: 8,
            unit_secs: 30.0,
            packs: &[(P1, 2), (P2, 1)],
            opens: vec![Recipe("base/assemble_pdc_twin_pierce_turret_section")],
            repeats: false,
        },
        Node {
            id: "base/vector_thrust",
            name: "Vector thrust",
            about: "The vector thruster.",
            needs: &["base/t2_metallurgy"],
            units: 10,
            unit_secs: 30.0,
            packs: &[(P1, 2), (P2, 1)],
            opens: vec![Recipe("base/assemble_vector_thruster_section")],
            repeats: false,
        },
        Node {
            id: "base/torpedo_bays",
            name: "Torpedo bays",
            about: "The Serpent and Lance torpedo bays, and torpedoes made in Production at \
                    every station you own.",
            needs: &["base/t2_metallurgy"],
            units: 20,
            unit_secs: 35.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Recipe("base/assemble_torpedo_section"),
                Recipe("base/assemble_lance_torpedo_section"),
                Recipe("base/torpedo"),
            ],
            repeats: false,
        },
        Node {
            id: "base/carbon_fibre_making",
            name: "Carbon fibre",
            about: "Carbon fibre made in Production at every station you own.",
            needs: &["base/t2_metallurgy"],
            units: 15,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![Recipe("base/carbon_fibre")],
            repeats: false,
        },
        Node {
            id: "base/composite_making",
            name: "Composite",
            about: "Composite made in Production at every station you own.",
            needs: &["base/carbon_fibre_making"],
            units: 20,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![Recipe("base/composite")],
            repeats: false,
        },
        Node {
            id: "base/armored_hulls",
            name: "Armored hulls",
            about: "The reinforced hull and the armoured controller.",
            needs: &["base/armor_plating"],
            units: 20,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Recipe("base/assemble_reinforced_hull_section"),
                Recipe("base/assemble_armoured_controller_section"),
            ],
            repeats: false,
        },
        Node {
            id: "base/freight_hulls",
            name: "Freight hulls",
            about: "The cargo and tank hulls and the wide-gate docking port.",
            needs: &["base/t2_metallurgy"],
            units: 20,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Recipe("base/assemble_cargo_hull_section"),
                Recipe("base/assemble_tank_hull_section"),
                Recipe("base/assemble_wide_docking_port_section"),
            ],
            repeats: false,
        },
        Node {
            id: "base/deep_mining",
            name: "Deep mining",
            about: "The wide intake and the long mining beam.",
            needs: &["base/t2_metallurgy", "base/mining_beam"],
            units: 15,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![
                Recipe("base/assemble_wide_intake_section"),
                Recipe("base/assemble_long_mining_beam_section"),
            ],
            repeats: false,
        },
        Node {
            id: "base/line_speed_2",
            name: "Craft Speed II",
            about: "Every recipe runs faster again in Production slots.",
            needs: &["base/t2_metallurgy", "base/line_speed_1"],
            units: 30,
            unit_secs: 30.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![Bonus(CraftTime, -10)],
            repeats: false,
        },
        Node {
            id: "base/research_speed_2",
            name: "Research Speed II",
            about: "Each unit of the player's research takes a tenth less time again.",
            needs: &["base/t2_metallurgy", "base/research_speed_1"],
            units: 25,
            unit_secs: 30.0,
            packs: &[(P2, 1)],
            opens: vec![Bonus(ResearchTime, -10)],
            repeats: false,
        },
        Node {
            id: "base/refit_cost_1",
            name: "Salvage Recovery I",
            about: "A wreck Strip recovers a tenth of the parts it would lose.",
            needs: &["base/t2_metallurgy"],
            units: 25,
            unit_secs: 30.0,
            packs: &[(P2, 1)],
            opens: vec![Salvage(10)],
            repeats: false,
        },
        Node {
            id: "base/storage_1",
            name: "Storage I",
            about: "Adds 25% of base Storage capacity at every station you own.",
            needs: &["base/t2_metallurgy"],
            units: 25,
            unit_secs: 30.0,
            packs: &[(P2, 1)],
            opens: vec![Bonus(StorageCap, 25)],
            repeats: false,
        },
        Node {
            id: "base/t3_composites",
            name: "Expert composites",
            about: "Expert research packs for advanced research.",
            needs: &["base/composite_making"],
            units: 40,
            unit_secs: 45.0,
            packs: &[(P1, 1), (P2, 1)],
            opens: vec![Recipe("base/expert_research_pack")],
            repeats: false,
        },
        Node {
            id: "base/railgun",
            name: "Railgun",
            about: "Rail slugs and the railgun lance.",
            needs: &["base/t3_composites", "base/pierce_pdc"],
            units: 20,
            unit_secs: 45.0,
            packs: &[(P2, 1), (P3, 1)],
            opens: vec![
                Recipe("base/rail_slug"),
                Recipe("base/assemble_railgun_lance_section"),
            ],
            repeats: false,
        },
        Node {
            id: "base/capital_thrust",
            name: "Capital thrust",
            about: "The capital thruster.",
            needs: &["base/t3_composites", "base/vector_thrust"],
            units: 20,
            unit_secs: 45.0,
            packs: &[(P2, 1), (P3, 1)],
            opens: vec![Recipe("base/assemble_capital_thruster_section")],
            repeats: false,
        },
        Node {
            id: "base/capital_hulls",
            name: "Capital hulls",
            about: "The Capital Bulkhead: reinforced plate at half again the integrity and mass.",
            needs: &["base/capital_thrust"],
            units: 25,
            unit_secs: 48.0,
            packs: &[(P2, 1), (P3, 1)],
            opens: vec![Recipe("base/assemble_capital_bulkhead_section")],
            repeats: false,
        },
        Node {
            id: "base/solar_panels",
            name: "Solar panels",
            about: "The solar panel section.",
            needs: &["base/t3_composites"],
            units: 15,
            unit_secs: 45.0,
            packs: &[(P2, 1), (P3, 1)],
            opens: vec![Recipe("base/assemble_solar_panel_section")],
            repeats: false,
        },
        Node {
            id: "base/ammo_time_2",
            name: "Ammo Craft Speed II",
            about: "Ammo recipes run faster again in Production slots.",
            needs: &["base/t3_composites", "base/ammo_time_1"],
            units: 25,
            unit_secs: 45.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(AmmoTime, -20)],
            repeats: false,
        },
        Node {
            id: "base/line_speed_3",
            name: "Craft Speed III+",
            about: "Each level closes a tenth of the gap to the 40% floor of recipe time in \
                    Production slots.",
            needs: &["base/t3_composites", "base/line_speed_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P1, 1), (P2, 1), (P3, 1)],
            opens: vec![Approach(CraftTime, 10)],
            repeats: true,
        },
        Node {
            id: "base/refit_cost_2",
            name: "Salvage Recovery II",
            about: "A wreck Strip recovers a tenth of the parts Salvage Recovery I leaves lost.",
            needs: &["base/t3_composites", "base/refit_cost_1"],
            units: 30,
            unit_secs: 45.0,
            packs: &[(P3, 1)],
            opens: vec![Salvage(10)],
            repeats: false,
        },
        // The repeating nodes and the storage line. A level past the
        // first takes 5 more units, so its packs and time rise with it.
        Node {
            id: "base/research_speed_3",
            name: "Research Speed III+",
            about: "Each level closes a twentieth of the gap to the 50% floor of the \
                    player's research unit time.",
            needs: &["base/t3_composites", "base/research_speed_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P3, 1)],
            opens: vec![Approach(ResearchTime, 5)],
            repeats: true,
        },
        Node {
            id: "base/salvage_recovery_3",
            name: "Salvage Recovery III+",
            about: "Each level of it makes a wreck Strip recover a twentieth of the parts the \
                    levels before leave lost.",
            needs: &["base/refit_cost_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P3, 1)],
            opens: vec![Salvage(5)],
            repeats: true,
        },
        Node {
            id: "base/ammo_time_3",
            name: "Ammo Craft Speed III+",
            about: "Each level closes a twentieth of the gap to the 40% floor of ammo recipe \
                    time in Production slots.",
            needs: &["base/ammo_time_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P3, 1)],
            opens: vec![Approach(AmmoTime, 5)],
            repeats: true,
        },
        Node {
            id: "base/storage_2",
            name: "Storage II",
            about: "Adds another 25% of base Storage capacity at every station you own.",
            needs: &["base/t3_composites", "base/storage_1"],
            units: 25,
            unit_secs: 45.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(StorageCap, 25)],
            repeats: false,
        },
        Node {
            id: "base/storage_3",
            name: "Storage III+",
            about: "Each level adds 5% of base Storage capacity at every station you own.",
            needs: &["base/storage_2"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(StorageCap, 5)],
            repeats: true,
        },
        Node {
            id: "base/torpedo_bays_2",
            name: "Torpedo Bays II",
            about: "The Dart torpedo bay. It fires the torpedoes Torpedo bays opens.",
            needs: &["base/torpedo_bays", "base/t3_composites"],
            units: 25,
            unit_secs: 48.0,
            packs: &[(P3, 1)],
            opens: vec![Recipe("base/assemble_dart_torpedo_section")],
            repeats: false,
        },
        Node {
            id: "base/rail_focus",
            name: "Rail focus",
            about: "Railguns on the ship you pilot kick back 25% less when they fire. The \
                    slug hits as hard as before.",
            needs: &["base/railgun"],
            units: 15,
            unit_secs: 40.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(RailRecoil, -25)],
            repeats: false,
        },
        Node {
            id: "base/rail_battery",
            name: "Rail battery",
            about: "Railguns on the ship you pilot take 15% less time to reload. Charge, \
                    damage and the magazine stay as they are.",
            needs: &["base/railgun"],
            units: 20,
            unit_secs: 45.0,
            packs: &[(P3, 1)],
            opens: vec![Bonus(RailReload, -15)],
            repeats: false,
        },
        Node {
            id: "base/heavy_railgun",
            name: "Heavy railgun",
            about: "The heavy lance.",
            needs: &["base/railgun"],
            units: 30,
            unit_secs: 60.0,
            packs: &[(P2, 1), (P3, 1)],
            opens: vec![Recipe("base/assemble_heavy_railgun_section")],
            repeats: false,
        },
    ];
    nodes.into_iter().map(Node::design).collect()
}
