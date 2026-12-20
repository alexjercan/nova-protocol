//! The base game's asteroid designs and mining rewards. `content gen` writes the gameplay into
//! `assets/base/asteroids/base.nova` and the look into
//! `assets/base/asteroids/base.content.ron`.
//!
//! A mined asteroid pays from the engine `on OnAsteroidMined` handler that
//! names it: its one-ore table rolls once per corner a pulse cuts. `plain` has
//! no handler, so its cuts pay nothing.

use nova_gameplay::prelude::{AssetRef, CargoDesign, CargoItemEntry};
use nova_lang::{
    ast::{AsteroidDecl, CallArg, CallArgValue, CallExpr, EventHandler, SlashId},
    lexer::Span,
};
use nova_scenario::prelude::{AsteroidPresentation, RockDesigns};

use super::items::{CARBON_ORE, IRON_ORE, STONE_ORE, WATER_ICE};

/// The `.nova` asteroid `base.bundle.ron` names for a `rock` body. Its
/// engine `OnAsteroidMined` handler names the stone ore a cut pays.
const ROCK_ASTEROID_ID: &str = "base/rock";

/// The `.nova` asteroid `base.bundle.ron` names for a `metal` body.
const METAL_ASTEROID_ID: &str = "base/metal";

/// The `.nova` asteroid `base.bundle.ron` names for an `ice` body.
const ICE_ASTEROID_ID: &str = "base/ice";

/// The `.nova` asteroid `base.bundle.ron` names for a `carbon` body.
const CARBON_ASTEROID_ID: &str = "base/carbon";

/// The `.nova` asteroid of the `plain` rendering control: no handler names
/// it, so a cut pays nothing. The manifest names it for no kind.
const PLAIN_ASTEROID_ID: &str = "base/plain";

/// Each base asteroid: design id, surface look preset and ore per cut corner.
const ASTEROIDS: [(&str, &str, Option<&str>); 5] = [
    (ROCK_ASTEROID_ID, "rock", Some(STONE_ORE)),
    (METAL_ASTEROID_ID, "metal", Some(IRON_ORE)),
    (ICE_ASTEROID_ID, "ice", Some(WATER_ICE)),
    (CARBON_ASTEROID_ID, "carbon", Some(CARBON_ORE)),
    (PLAIN_ASTEROID_ID, "plain", None),
];

/// The id of the table asteroid `id` rolls per cut corner.
fn ore_table_id(id: &str) -> String {
    format!("{id}_ore")
}

fn call(name: &str, arg: &str, value: CallArgValue) -> CallExpr {
    CallExpr {
        name: name.to_string(),
        args: vec![CallArg {
            name: Some(arg.to_string()),
            value,
        }],
        span: Span::default(),
    }
}

/// The shipped pool and default for builder-based rigs that skip the merge.
pub(crate) fn rock_designs() -> RockDesigns {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/base/base.bundle.ron");
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let manifest: nova_mod_format::BundleManifest =
        ron::from_str(&source).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    RockDesigns::checked(
        &manifest.rock_designs.expect("base authors rock selection"),
        |design| {
            ASTEROIDS
                .iter()
                .find(|(id, _, _)| *id == design.as_str())
                .map(|(_, kind, _)| *kind)
        },
    )
    .expect("each base rock design is an asteroid of its kind")
}

/// The asteroid declarations, in file order.
pub(crate) fn asteroid_decls() -> Vec<AsteroidDecl> {
    ASTEROIDS
        .iter()
        .map(|&(id, kind, _)| AsteroidDecl {
            id: SlashId::new(id),
            kind: kind.to_string(),
            span: Span::default(),
        })
        .collect()
}

/// The one-ore table of each ore-bearing asteroid, in file order.
pub(crate) fn ore_tables() -> Vec<CargoDesign> {
    ASTEROIDS
        .iter()
        .filter_map(|&(id, _, ore)| {
            Some(CargoDesign {
                id: ore_table_id(id).as_str().into(),
                items: vec![CargoItemEntry {
                    item: ore?.into(),
                    qty: (1, 1),
                    weight: None,
                }],
                credits: None,
                rolls: 0,
            })
        })
        .collect()
}

/// The engine `on OnAsteroidMined` handler of each ore-bearing asteroid, in
/// file order: it names the rock and spawns its ore table.
pub(crate) fn mined_handlers() -> Vec<EventHandler> {
    ASTEROIDS
        .iter()
        .filter(|(_, _, ore)| ore.is_some())
        .map(|&(id, _, _)| EventHandler {
            event: "OnAsteroidMined".to_string(),
            once: None,
            label: None,
            at: None,
            filters: vec![call(
                "asteroid",
                "id",
                CallArgValue::SlashId(SlashId::new(id)),
            )],
            actions: vec![call(
                "spawn_canister",
                "cargo",
                CallArgValue::SlashId(SlashId::new(ore_table_id(id))),
            )],
            span: Span::default(),
        })
        .collect()
}

/// The look of each asteroid, in file order.
pub(crate) fn presentations() -> Vec<AsteroidPresentation> {
    ASTEROIDS
        .iter()
        .map(|&(id, _, _)| AsteroidPresentation {
            id: id.to_string(),
            texture: AssetRef::from("self://textures/asteroid.png".to_string()),
            destroy_sound: Some(AssetRef::from("self://sounds/destroy_rock.wav")),
        })
        .collect()
}
