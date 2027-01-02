//! The base game's streamed world: which rocks, worlds and ships a cell holds.
//!
//! Policy, not mechanism. `nova_world` owns the check every manifest passes;
//! this module and the cluster policy beside it decide where the world's
//! places are, what they are FILLED with out of shipped content, and how far
//! apart it stands them. It takes no list from a caller.

use std::{collections::BTreeMap, sync::Arc};

use bevy_rand::prelude::WyRand;
use nova_assets::prelude::{ContentCatalogDigest, LoadedSectionPacks};
use nova_events::prelude::{Meters, WorldExtentType};
use nova_gameplay::prelude::{
    CargoDesignId, Fnv32, GameCargoTables, GameItems, GameRecipes, GameResearchTree, ItemDesignId,
    ShipInventoryStock, ShipRoleType,
};
use nova_scenario::prelude::{RockDesigns, ShipDesign};
use nova_ship::prelude::{GameStyles, SectionKind};
use nova_world::prelude::*;
use rand::{RngExt, SeedableRng};

use crate::{
    civilizations::Civilization,
    clusters::{plan_sector, validate_cluster_geometry},
    environment::EnvironmentFields,
    ship_parts::{station_carries, ShipPartFault, ShipPartPack, ShipPartSnapshot},
    station_layout::STATION_FAMILIES,
};

/// Extra room this generator keeps between every pair of clearance spheres
/// in one cell.
///
/// A sector whose bodies merely fail to intersect still reads as a pile. The
/// margin is what makes a generated cell look placed. `validate_manifest`
/// refuses only an overlap; this margin is the generator's own. Two bodies in
/// neighbouring cells are kept apart by the faces instead: each clearance
/// sphere stands wholly inside its own cell.
pub const CLEARANCE_MARGIN: Meters = Meters(500.0);

/// The widest cell edge this generator fills.
///
/// Measurement, not geometry: the cluster halo stays finite at any edge, but
/// 128 km is the widest edge the generator has been measured at, and a cell
/// replays more clusters as its volume grows. The limit stays until a
/// measurement moves it. Refusing the edge at the config fails before anything
/// streams.
const SECTOR_EDGE_MAX: Meters = Meters(128_000.0);

/// The base game's sector generator: a cell filled from the cluster policy.
///
/// Each cell replays the clusters whose bodies can reach it, keeps the bodies
/// whose centres it holds, and draws a small background scatter only when it
/// owns none. Every choice is drawn from streams keyed by the seed and a
/// lattice node or the cell, in a fixed order, so a cell is the same cell in
/// any visit order.
///
/// Asteroids come from the base bundle's ordered [`RockDesigns`] pool. The
/// engine still selects planet types. Ship parts come from the pinned loaded
/// catalog snapshot. Generated stock reads masses from the pinned item catalog.
///
/// The extent says which cells it fills: a cell outside describes as empty,
/// and a cell inside describes as the same cell of the unbounded world.
#[derive(Clone, Debug)]
pub struct NovaLayeredWorld {
    parts: Arc<ShipPartSnapshot>,
    catalog: ContentCatalogDigest,
    items: Arc<GameItems>,
    cargo: Arc<GameCargoTables>,
    loot_table: Option<CargoDesignId>,
    #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "test-support")))]
    pub(crate) fixture_cargo: Option<crate::test_support::FixtureCargo>,
    rocks: RockDesigns,
    extent: WorldExtentType,
}

/// Equal when both pin one catalog, one ship-part snapshot and one set of
/// rock designs, and fill one extent. Compares two digests, never the parts, so the arming check stays
/// cheap every frame. The catalog digest also covers the items. The extent
/// takes part, so a Retry on another extent re-arms the world.
impl PartialEq for NovaLayeredWorld {
    fn eq(&self, other: &Self) -> bool {
        #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "test-support")))]
        if self.fixture_cargo != other.fixture_cargo {
            return false;
        }
        self.catalog == other.catalog
            && self.parts.content_hash() == other.parts.content_hash()
            && self.rocks == other.rocks
            && self.extent == other.extent
            && self.loot_table == other.loot_table
    }
}

impl NovaLayeredWorld {
    /// Pin the ship parts of `loaded` and the digest of the catalog they came
    /// from, and fill the cells of `extent`. Builds the snapshot once; a
    /// clone shares it.
    ///
    /// `styles` is only checked, and its palette ids pinned: the digest
    /// already covers them, so the arming check refuses a style or palette
    /// change like any other content change.
    ///
    /// # Errors
    ///
    /// Every fault [`ShipPartSnapshot::build`] finds in the loaded sections,
    /// [`ShipPartFault::MissingRoleStyle`] for each palette role style
    /// `styles` does not hold,
    /// [`ShipPartFault::MissingPaletteStationStyle`] for each palette
    /// station style it does not hold, and
    /// [`ShipPartFault::MissingStationPart`] for each family a station
    /// carries with no part the universal research opens
    /// (`GameResearchTree::universal`), and
    /// [`ShipPartFault::TooFewPalettes`] for a palette catalog too small to
    /// keep neighbours apart.
    pub fn from_loaded(
        loaded: &LoadedSectionPacks,
        styles: &GameStyles,
        items: &GameItems,
        recipes: &GameRecipes,
        research: &GameResearchTree,
        cargo: &GameCargoTables,
        rocks: &RockDesigns,
        extent: WorldExtentType,
    ) -> Result<Self, Vec<ShipPartFault>> {
        let packs: Vec<ShipPartPack> = loaded
            .packs
            .iter()
            .map(|pack| ShipPartPack {
                id: pack.id.clone(),
                dependencies: pack.dependencies.clone(),
                sections: pack.sections.clone(),
            })
            .collect();
        let mut faults: Vec<ShipPartFault> = styles
            .palettes
            .iter()
            .flat_map(|palette| {
                ShipRoleType::ALL
                    .into_iter()
                    .map(move |role| (palette, role, palette.styles.get(role)))
            })
            .filter(|(_, _, style)| styles.get_style(style).is_none())
            .map(|(palette, role, style)| ShipPartFault::MissingRoleStyle {
                palette: palette.id.clone(),
                role,
                style: style.to_string(),
            })
            .collect();
        faults.extend(
            styles
                .palettes
                .iter()
                .map(|palette| (palette, &palette.styles.station))
                .filter(|(_, style)| styles.get_style(style).is_none())
                .map(
                    |(palette, style)| ShipPartFault::MissingPaletteStationStyle {
                        palette: palette.id.clone(),
                        style: style.clone(),
                    },
                ),
        );
        match ShipPartSnapshot::build(&packs, &styles.palettes, research, recipes) {
            Ok(parts) => {
                faults.extend(
                    STATION_FAMILIES
                        .into_iter()
                        .filter(|family| !parts.universal(*family).any(station_carries))
                        .map(|family| ShipPartFault::MissingStationPart { family }),
                );
                if faults.is_empty() {
                    Ok(Self {
                        parts: Arc::new(parts),
                        catalog: loaded.digest,
                        items: Arc::new(items.clone()),
                        cargo: Arc::new(cargo.clone()),
                        loot_table: None,
                        #[cfg(all(
                            not(target_arch = "wasm32"),
                            any(test, feature = "test-support")
                        ))]
                        fixture_cargo: None,
                        rocks: rocks.clone(),
                        extent,
                    })
                } else {
                    Err(faults)
                }
            }
            Err(mut part_faults) => {
                part_faults.extend(faults);
                Err(part_faults)
            }
        }
    }

    /// The ship parts this world was armed with.
    pub fn parts(&self) -> &ShipPartSnapshot {
        &self.parts
    }

    /// The digest of the catalog this world was armed over.
    pub fn catalog(&self) -> ContentCatalogDigest {
        self.catalog
    }

    /// The item catalog this world was armed with.
    pub fn items(&self) -> &GameItems {
        &self.items
    }

    pub(crate) fn cargo_tables(&self) -> &GameCargoTables {
        &self.cargo
    }

    pub(crate) fn cargo(&self) -> CargoInput<'_> {
        CargoInput {
            tables: &self.cargo,
            #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "test-support")))]
            fixture: self.fixture_cargo.as_ref(),
        }
    }

    /// The rock designs this world was armed with.
    pub fn rocks(&self) -> &RockDesigns {
        &self.rocks
    }

    /// The cells this world fills.
    pub fn extent(&self) -> &WorldExtentType {
        &self.extent
    }

    /// Pin the scenario's loot table. Content projection validates authored
    /// scenarios; direct runtime callers must supply the same valid table.
    pub(crate) fn with_loot_table(mut self, loot_table: Option<CargoDesignId>) -> Self {
        if self.loot_table != loot_table {
            if let Some(id) = &loot_table {
                self.cargo
                    .canister_loot(id, &self.items)
                    .unwrap_or_else(|fault| panic!("nova_world_base: {fault}"));
            }
            self.loot_table = loot_table;
        }
        self
    }

    /// This world over `extent` instead: the same pinned content, sharing
    /// the snapshot.
    pub(crate) fn over(&self, extent: WorldExtentType) -> Self {
        Self {
            extent,
            ..self.clone()
        }
    }
}

impl SectorGenerator for NovaLayeredWorld {
    /// Refuse an edge wider than the 128 km `SECTOR_EDGE_MAX`, one too narrow
    /// to hold the widest core of worlds or background scatter, and the
    /// cluster bands `validate_cluster_geometry` refuses.
    fn validate(&self, geometry: WorldGeometry) -> Result<(), SectorFault> {
        if geometry.sector_edge > SECTOR_EDGE_MAX {
            return Err(SectorFault::Config {
                field: "sector_edge",
                value: format!(
                    "{} m, wider than the {} m edge limit",
                    geometry.sector_edge.get(),
                    SECTOR_EDGE_MAX.get()
                ),
            });
        }
        validate_cluster_geometry(geometry)
    }

    /// A cell outside the
    /// extent holds nothing. A cell inside plans as it would in the unbounded
    /// world: no draw reads the extent.
    fn generate(&self, input: SectorGenerationInput) -> Result<SectorManifest, SectorFault> {
        if !self.extent.contains(input.coord) {
            return Ok(SectorManifest {
                coord: input.coord,
                cluster_types: Vec::new(),
                asteroids: Vec::new(),
                planets: Vec::new(),
                ships: Vec::new(),
                stations: Vec::new(),
                canisters: Vec::new(),
                clouds: Vec::new(),
            });
        }
        let mut manifest = plan_sector(
            &EnvironmentFields::new(input.seed),
            &self.parts,
            &self.items,
            self.cargo(),
            input,
        )?
        .manifest(&self.rocks)?;
        if let Some(id) = &self.loot_table {
            let table = self
                .cargo
                .get(id)
                .expect("the pinned loot table was checked");
            let canister = crate::loot::plan_canister(input, &manifest, &self.items, table);
            manifest.canisters.extend(canister);
        }
        Ok(manifest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_cargo_requires_a_profile_and_does_not_infer_tables_for_empty_roles() {
        let world = crate::tests::fixture_world();
        let civilization = crate::CivilizationField::new(7).civilization([0, 0, 0]);
        let mut tables = world.cargo_tables().clone();
        let palette = world.parts().palette(civilization.id).to_string();
        let role = CargoRole::Ship(ShipRoleType::Civilian);
        let mut rng = WyRand::seed_from_u64(7);
        let missing = CargoInput {
            tables: &tables,
            fixture: None,
        }
        .select(world.parts(), &civilization, role, &mut rng)
        .unwrap_err();
        assert_eq!(
            missing,
            format!("palette '{palette}' has no authored cargo profile")
        );
        tables.factions.insert(palette, BTreeMap::new());
        let empty = CargoInput {
            tables: &tables,
            fixture: None,
        }
        .select(world.parts(), &civilization, role, &mut rng)
        .unwrap();
        assert!(
            empty.is_none(),
            "a named table is not an implicit role pool"
        );
    }

    fn layered(sector_edge: Meters) -> WorldConfig<NovaLayeredWorld> {
        WorldConfig {
            seed: 20_260_922,
            sector_edge,
            active_radius: 2,
            generator: crate::tests::fixture_world(),
        }
    }

    /// The floor is set by the widest core of worlds: four 1,696 m planetoids
    /// at the corners of a tetrahedron at the outer spacing, so the core
    /// reaches 4,330 m from its anchor and a cell has to be twice that wide.
    /// That is wider than the widest background scatter needs, so it is the
    /// floor a narrow edge meets. Naming the core tells a caller what they
    /// would have to shrink.
    #[test]
    fn an_edge_too_narrow_to_hold_a_core_of_worlds_is_refused() {
        for edge in [Meters(1_000.0), Meters(7_500.0), Meters(8_660.0)] {
            let fault = layered(edge)
                .validate()
                .expect_err("a cell narrower than its own core of worlds must refuse");
            assert!(
                matches!(
                    &fault,
                    SectorFault::Config { field: "sector_edge", value }
                        if value.contains("core of planetoids")
                ),
                "a {edge:?} cell must refuse by naming the core of planetoids, got {fault:?}"
            );
        }
        assert!(
            layered(Meters(8_661.0)).validate().is_ok(),
            "a cell just wide enough for a 4,330 m core must arm"
        );
    }

    /// The 128 km limit itself arms, and the next `f32` above it refuses by
    /// naming the edge and the limit.
    #[test]
    fn an_edge_wider_than_the_edge_limit_is_refused() {
        assert!(
            layered(SECTOR_EDGE_MAX).validate().is_ok(),
            "the 128 km edge limit must arm"
        );
        assert_eq!(
            layered(Meters(SECTOR_EDGE_MAX.get().next_up())).validate(),
            Err(SectorFault::Config {
                field: "sector_edge",
                value: "128000.01 m, wider than the 128000 m edge limit".to_string(),
            }),
        );
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CargoInput<'a> {
    pub(crate) tables: &'a GameCargoTables,
    #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "test-support")))]
    pub(crate) fixture: Option<&'a crate::test_support::FixtureCargo>,
}

#[derive(Clone, Copy)]
pub(crate) enum CargoRole {
    Ship(ShipRoleType),
    Station,
}

impl CargoRole {
    fn label(self) -> &'static str {
        match self {
            Self::Ship(role) => role.label(),
            Self::Station => "station",
        }
    }
}

impl<'a> CargoInput<'a> {
    fn select(
        self,
        parts: &ShipPartSnapshot,
        civilization: &Civilization,
        role: CargoRole,
        rng: &mut WyRand,
    ) -> Result<Option<&'a CargoDesignId>, String> {
        #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "test-support")))]
        if let Some(fixture) = self.fixture {
            return Ok(Some(fixture.table(role, civilization)));
        }
        let palette = parts.palette(civilization.id);
        let profile = self
            .tables
            .factions
            .get(palette.as_str())
            .ok_or_else(|| format!("palette '{palette}' has no authored cargo profile"))?;
        Ok(profile
            .get(role.label())
            .filter(|ids| !ids.is_empty())
            .map(|ids| &ids[rng.random_range(0..ids.len())]))
    }
}

/// The starter stock, credits and independent scarcity targets of a generated hull.
#[expect(
    clippy::too_many_arguments,
    reason = "cargo depends on the selected hull, faction, role and catalogs"
)]
pub(crate) fn generated_cargo(
    cargo: CargoInput<'_>,
    parts: &ShipPartSnapshot,
    items: &GameItems,
    civilization: &Civilization,
    role: CargoRole,
    id: &str,
    hull: &ShipDesign,
    carrier: bool,
) -> Result<(ShipInventoryStock, u32, BTreeMap<ItemDesignId, u32>), SectorFault> {
    let mut rng = WyRand::seed_from_u64(u64::from(
        Fnv32::new()
            .write(&civilization.id.world_seed.to_le_bytes())
            .write(b"spawn_cargo")
            .write(id.as_bytes())
            .finish(),
    ));
    let refuse = |value| SectorFault::Generation {
        id: id.into(),
        field: "cargo",
        value,
    };
    let Some(table_id) = cargo
        .select(parts, civilization, role, &mut rng)
        .map_err(refuse)?
    else {
        return Ok(Default::default());
    };
    let tables = cargo.tables;
    let table = tables
        .get(table_id)
        .ok_or_else(|| refuse(format!("unknown table '{table_id}' for {}", role.label())))?;
    let targets = table.station_targets(&tables.constants, civilization.advancement);
    if carrier {
        // Mine and trade crews carry station resources, not free starter stock.
        return Ok((ShipInventoryStock::default(), 0, targets));
    }
    let (stock, credits) = table.roll(&tables.constants, civilization.advancement, &mut rng);
    let hulls = hull
        .sections
        .iter()
        .filter(|section| {
            parts.parts().iter().any(|part| {
                part.id() == section.source.prototype_id()
                    && matches!(part.config.kind, SectionKind::Hull(_))
            })
        })
        .count() as u64;
    let mass = stock.mass_g(items);
    let capacity = hulls * tables.constants.0.hull_section_cargo_g;
    if mass > capacity {
        return Err(refuse(format!(
            "table '{table_id}': {mass} g exceeds {capacity} g capacity"
        )));
    }
    Ok((stock, credits, targets))
}
