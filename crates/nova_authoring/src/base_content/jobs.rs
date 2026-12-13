//! Built-in station offers and charter milestones.

use nova_gameplay::prelude::{ItemCategoryType, JobDesign};
use nova_lang::ast::{BinaryOp, CallArgValue, Expr, JobKind};

pub(crate) fn job_catalog() -> Vec<JobDesign> {
    use JobKind::{Bounty, Delivery, Distress, Escort, OwnStation, RaidShips, Salvage, Supply};

    let var = |name: &str| Expr::Var(name.into());
    let number = Expr::Number;
    let binary = |op, lhs, rhs| Expr::Binary {
        lhs: Box::new(lhs),
        op,
        rhs: Box::new(rhs),
    };
    let add = |lhs, rhs| binary(BinaryOp::Add, lhs, rhs);
    let mul = |lhs, rhs| binary(BinaryOp::Mul, lhs, rhs);
    let item_value = || mul(var("qty"), var("item_ask_cr"));
    let range = || mul(var("distance_m"), number(0.03));
    let jobs = [
        (
            "ore_delivery",
            "Ore delivery",
            Delivery,
            5,
            false,
            add(number(250.0), mul(number(1.5), item_value())),
        ),
        (
            "salvage_run",
            "Salvage run",
            Salvage,
            5,
            false,
            add(number(500.0), add(range(), mul(number(0.5), item_value()))),
        ),
        (
            "freight_delivery",
            "Freight delivery",
            Delivery,
            4,
            false,
            add(number(350.0), mul(number(1.5), item_value())),
        ),
        (
            "raider_bounty",
            "Raider bounty",
            Bounty,
            4,
            true,
            add(number(1200.0), mul(var("target_sections"), number(250.0))),
        ),
        (
            "patrol_escort",
            "Patrol escort",
            Escort,
            4,
            true,
            add(
                number(800.0),
                add(range(), mul(var("cargo_cr"), number(0.25))),
            ),
        ),
        (
            "distress_call",
            "Distress call",
            Distress,
            2,
            false,
            add(number(600.0), range()),
        ),
        (
            "supply_run",
            "Supply run",
            Supply,
            3,
            false,
            add(number(400.0), add(range(), mul(number(1.5), item_value()))),
        ),
        (
            "outlaw_raid",
            "Ships raided",
            RaidShips,
            0,
            false,
            mul(number(1000.0), var("count")),
        ),
        (
            "first_station",
            "Stations owned",
            OwnStation,
            0,
            false,
            mul(number(10000.0), var("count")),
        ),
    ];
    jobs.into_iter()
        .map(|(key, name, kind, weight, armed, reward_cr)| JobDesign {
            id: format!("base/{key}").as_str().into(),
            name: name.into(),
            kind,
            weight,
            player_filter: armed.then(|| CallArgValue::Ident("armed".into())),
            items: Vec::new(),
            qty: None,
            item_category: match key {
                "ore_delivery" => Some(ItemCategoryType::Raw),
                "freight_delivery" => Some(ItemCategoryType::Material),
                _ => None,
            },
            targets: Vec::new(),
            reward_cr,
        })
        .collect()
}
