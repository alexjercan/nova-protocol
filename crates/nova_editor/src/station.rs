//! A ship node marked as a STATION: the station design the sandbox writes for
//! it, and the faults that keep it from spawning as one.
//!
//! The builder authors only the hull and the mark. Everything else a
//! [`StationDesignPrototype`] states is a sandbox default, chosen to match what the
//! generated stations offer: the four dock services, every node of the
//! research tree, so it builds every part a node opens, the waystation's storage cap and credits,
//! the waystation's role goods cut to the hull's hold, and the hull's first
//! docking port, in design order, as the port it keeps for the player. The
//! editor has no panel for those; a save rewrites them from these defaults
//! every time.
//!
//! The faults are [`lint_station_design`]'s own errors, so the editor refuses
//! exactly what the content lint refuses: no docking port, a thruster, no
//! controller, or a hull whose sections do not make one connected ship.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::{
    GameItems, GameResearchTree, ItemDesignId, ItemRoleType, ShipInventoryStock,
};
use nova_scenario::prelude::{
    lint_station_design, resolve_ship_design, GameShipDesigns, KnownSections, LintSeverity,
    ShipDesign, ShipDesignSource, ShipIntegrityConfig, StationDesign, StationDesignId,
    StationDesignPrototype, StationServiceType, STATION_COLLAPSE_THRESHOLD,
};
use nova_ship::prelude::{GameSections, GameStyles, SectionKind};

use crate::{
    project::ids::design_id,
    scenario::{ship_design, HullForm, LoweredFleet, LoweredShip, SANDBOX_ID},
};

/// The services a sandbox station offers: the four every generated station
/// docks a ship for.
const SERVICES: [StationServiceType; 4] = [
    StationServiceType::Rebuild,
    StationServiceType::Refit,
    StationServiceType::Trade,
    StationServiceType::Storage,
];

/// Grams a sandbox station stores for a docked ship: the base waystation's
/// cap, so a docked ship reads the same store here as at a shipped station.
const STORAGE_CAP_G: u32 = 100_000;

/// The credits a sandbox station trades with: the base waystation's.
const CREDITS: u32 = 5_000;

/// The goods a sandbox station opens with, before the hold cuts them: the
/// base waystation's role goods, in the order the hold is filled.
///
/// Roles rather than the waystation's section parts, because a role item is
/// one every item pack must carry, so the line resolves under any mod set.
const STOCK: [(ItemRoleType, u32); 3] = [
    (ItemRoleType::HullPlate, 8),
    (ItemRoleType::Rations, 20),
    (ItemRoleType::SalvagedParts, 10),
];

/// What a sandbox station says about itself in a picker.
const ABOUT: &str = "A station built in the sandbox editor.";

/// The source a station fault is filed under. The editor files nothing; the
/// lint wants a name for the report it would write.
const LINT_SOURCE: &str = "editor";

/// The id the station design of `ship` is spawned by.
///
/// A SAVE writes it under the scenario's namespace, as it writes a ship
/// prototype. Play registers it into the live catalog for the session, so it
/// is namespaced under the sandbox's id there: a node id must not replace a
/// shipped station of the same name.
pub(crate) fn station_design_id(ship: &LoweredShip, form: HullForm) -> StationDesignId {
    match form {
        HullForm::Prototype { scenario } => design_id(scenario, &ship.id).as_str().into(),
        HullForm::Inline => format!("{SANDBOX_ID}_{}", ship.id).as_str().into(),
    }
}

/// The station design a marked ship spawns as, under the id `form` names.
///
/// `sections` resolves the hull to measure its hold; `items` weighs the
/// stock; the station holds every node of `research`. A stock line whose item the catalog lacks is left out, and a line
/// is cut to the whole items that still fit, so the spawn never overfills the
/// hold the lint checks it against.
pub(crate) fn station_design(
    ship: &LoweredShip,
    form: HullForm,
    sections: &GameSections,
    items: &GameItems,
    research: &GameResearchTree,
) -> StationDesignPrototype {
    let hull = ShipDesign {
        integrity: ShipIntegrityConfig {
            collapse_threshold: Some(STATION_COLLAPSE_THRESHOLD),
        },
        ..ship_design(ship)
    };
    let (resolved, _) = resolve_ship_design(
        &ShipDesignSource::Inline(hull.clone()),
        &GameShipDesigns::default(),
        sections,
    );
    StationDesignPrototype {
        id: station_design_id(ship, form),
        name: ship.station_name(),
        about: ABOUT.to_string(),
        design: StationDesign {
            hull,
            services: SERVICES.to_vec(),
            // The whole tree: a station built here has no civilization to
            // draw a subset, and it builds every part a node opens.
            research: research.iter().map(|node| node.id.clone()).collect(),
            // Every part it builds may be fired from its hold, so it crafts
            // every station recipe.
            advancement: 1.0,
            storage_cap_g: STORAGE_CAP_G,
            stock: stock_within(u64::from(resolved.cargo_capacity_g()), items),
            credits: CREDITS,
            // A hull with no docking port keeps an empty id, which the lint
            // refuses with the missing port.
            kept_port: resolved
                .sections
                .iter()
                .find(|section| matches!(section.config.kind, SectionKind::Docking(_)))
                .map(|section| section.id.clone())
                .unwrap_or_default(),
        },
    }
}

/// Whether `held` is the design [`station_design`] writes for `ship`, as far as
/// a hull says: `builds` and `stock` follow the catalogs, and a hand-written
/// station differs in what it says about itself long before those.
pub(crate) fn is_stock_station(held: &StationDesignPrototype, ship: &LoweredShip) -> bool {
    let hull = ShipDesign {
        integrity: ShipIntegrityConfig {
            collapse_threshold: Some(STATION_COLLAPSE_THRESHOLD),
        },
        presentation: held.design.hull.presentation.clone(),
        ..ship_design(ship)
    };
    held.name == ship.station_name()
        && held.about == ABOUT
        && held.design.services == SERVICES
        && held.design.storage_cap_g == STORAGE_CAP_G
        && held.design.credits == CREDITS
        && format!("{:?}", held.design.hull) == format!("{hull:?}")
}

/// [`STOCK`], cut to `capacity_g` in the order it is listed.
fn stock_within(capacity_g: u64, items: &GameItems) -> ShipInventoryStock {
    let mut free_g = capacity_g;
    let mut lines = Vec::new();
    for (role, wanted) in STOCK {
        let id = ItemDesignId::from(role);
        let Some(item) = items.get(&id) else {
            continue;
        };
        let fits = free_g / u64::from(item.mass_g.max(1));
        let count = u32::try_from(fits.min(u64::from(wanted))).unwrap_or(wanted);
        if count == 0 {
            continue;
        }
        free_g -= item.stack_mass_g(count);
        lines.push((id, count));
    }
    ShipInventoryStock::new(lines)
}

/// Why `design` cannot spawn as a station, one line per fault, or empty when
/// it can. The station lint's errors, with the `station '<id>': ` lead it
/// writes taken off: the reader already knows which station they are on.
pub(crate) fn station_faults(
    design: &StationDesignPrototype,
    sections: &GameSections,
    items: &GameItems,
    styles: &GameStyles,
    research: &GameResearchTree,
) -> Vec<String> {
    let lead = format!("station '{}': ", design.id);
    lint_station_design(
        design.id.as_str(),
        &design.design,
        &KnownSections::from_configs(&sections.0),
        items,
        styles,
        research,
        LINT_SOURCE,
    )
    .into_iter()
    .filter(|issue| issue.severity == LintSeverity::Error)
    .map(|issue| {
        issue
            .message
            .strip_prefix(&lead)
            .map_or_else(|| issue.message.clone(), str::to_string)
    })
    .collect()
}

/// A fault as the one-line Station Check row shows it: the clause before the
/// lint's explanation.
pub(crate) fn short_fault(fault: &str) -> &str {
    fault.split_once("; ").map_or(fault, |(clause, _)| clause)
}

/// The catalogs a station design is built and checked against.
///
/// Optional because a rig that merged no content still runs the editor: with
/// no sections every catalog part is unknown and every station is refused,
/// which is the honest answer for a hull nothing can resolve.
#[derive(SystemParam)]
pub(crate) struct StationCatalogs<'w> {
    sections: Option<Res<'w, GameSections>>,
    items: Option<Res<'w, GameItems>>,
    styles: Option<Res<'w, GameStyles>>,
    research: Option<Res<'w, GameResearchTree>>,
}

impl StationCatalogs<'_> {
    /// Hand `read` the section, item and style catalogs and the research
    /// tree, or empty ones in a rig that merged none.
    fn with<R>(
        &self,
        read: impl FnOnce(&GameSections, &GameItems, &GameStyles, &GameResearchTree) -> R,
    ) -> R {
        let (no_sections, no_items, no_styles, no_research) = (
            GameSections::default(),
            GameItems::default(),
            GameStyles::default(),
            GameResearchTree::default(),
        );
        read(
            self.sections.as_deref().unwrap_or(&no_sections),
            self.items.as_deref().unwrap_or(&no_items),
            self.styles.as_deref().unwrap_or(&no_styles),
            self.research.as_deref().unwrap_or(&no_research),
        )
    }

    /// Every station design `fleet` spawns, in the form asked for, each with
    /// its faults. Empty faults mean the design spawns as a station.
    pub(crate) fn designs(
        &self,
        fleet: &LoweredFleet,
        form: HullForm,
    ) -> Vec<(StationDesignPrototype, Vec<String>)> {
        self.with(|sections, items, styles, research| {
            fleet
                .stations()
                .map(|ship| {
                    let design = station_design(ship, form, sections, items, research);
                    let faults = station_faults(&design, sections, items, styles, research);
                    (design, faults)
                })
                .collect()
        })
    }

    /// Every marked ship of `fleet` that Play would spawn and that cannot
    /// spawn as a station, by name, with its faults. A marked ship with no
    /// sections is not here: Play skips a blank ship whatever it is marked.
    pub(crate) fn refused(&self, fleet: &LoweredFleet) -> Vec<(String, Vec<String>)> {
        fleet
            .stations()
            .filter(|ship| !ship.sections.is_empty())
            .filter_map(|ship| {
                let faults = self.faults_of(ship);
                (!faults.is_empty()).then(|| (ship.station_name(), faults))
            })
            .collect()
    }

    /// The faults of ONE lowered ship's station design: what the inspector's
    /// Station Check row reads.
    pub(crate) fn faults_of(&self, ship: &LoweredShip) -> Vec<String> {
        self.with(|sections, items, styles, research| {
            station_faults(
                &station_design(ship, HullForm::Inline, sections, items, research),
                sections,
                items,
                styles,
                research,
            )
        })
    }
}

#[cfg(test)]
mod tests;
