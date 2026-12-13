//! A generated station for an example: the open world's station generator
//! run on the loaded parts, for one archetype, advancement and seed.
//!
//! Include with `#[path = "../shared/generated_station.rs"] mod
//! generated_station;`.

use nova_gameplay::prelude::CivilizationId;
use nova_protocol::prelude::*;

/// The layout and the generated station a living Neutral civilization at
/// `advancement` builds in `archetype` from the parts of `loaded`, as the
/// open world builds one, against the loaded `research` tree.
///
/// # Panics
///
/// When the loaded parts do not build a snapshot or the generator fails:
/// the example cannot stand its station.
pub fn generated_station_design(
    loaded: &LoadedSectionPacks,
    research: &GameResearchTree,
    items: &GameItems,
    archetype: StationArchetypeType,
    advancement: f32,
    seed: u32,
) -> (StationLayout, GeneratedStation) {
    let packs: Vec<ShipPartPack> = loaded
        .packs
        .iter()
        .map(|pack| ShipPartPack {
            id: pack.id.clone(),
            dependencies: pack.dependencies.clone(),
            sections: pack.sections.clone(),
        })
        .collect();
    let snapshot = ShipPartSnapshot::build(
        &packs,
        &nova_authoring::generation::build_palettes(),
        research,
        &nova_gameplay::prelude::GameRecipes::new(nova_authoring::generation::build_recipes()),
    )
    .unwrap_or_else(|faults| panic!("generated station: the loaded parts are refused: {faults:?}"));
    let civilization = Civilization {
        id: CivilizationId {
            world_seed: seed,
            node: [0, 0, 0],
        },
        centroid: Meters3::ZERO,
        status: CivilizationStatusType::Living,
        advancement,
        role_preference: [1.0; 4],
        relation: RelationType::Neutral,
        lawful: false,
    };
    let layout = generate_station(
        &snapshot,
        StationLayoutRequest {
            seed,
            civilization: civilization.id,
            archetype,
            advancement,
        },
    )
    .unwrap_or_else(|failure| panic!("generated station: {failure}"));
    let station = generated_station(
        &snapshot,
        items,
        &GameConsumables::default(),
        &GameRecipes::default(),
        &layout,
        &civilization,
    )
    .unwrap_or_else(|failure| panic!("generated station: {failure}"));
    (layout, station)
}
