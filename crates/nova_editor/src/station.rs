//! A ship node marked as a STATION: the station design the sandbox writes for
//! it, and the faults that keep it from spawning as one.
//!
//! The builder authors only the hull and the mark. Everything else a
//! [`StationDesignPrototype`] and its spawn state is a sandbox default, chosen
//! to match what the generated stations hold: every node of the research tree,
//! so it builds every part a node opens, and the hull's first docking port, in
//! design order, as the port it keeps for the player. The spawn
//! ([`StationStock`]) trades at full advancement with the waystation's credits
//! and opens with the waystation's role goods cut to the hull's hold. The
//! editor has no panel for those; a save rewrites them from these defaults
//! every time.
//!
//! The faults are [`lint_station_design`]'s own errors, so the editor refuses
//! exactly what the content lint refuses: no docking port, a thruster, no
//! controller, or a hull whose sections do not make one connected ship.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::{GameItems, GameResearchTree, ItemCategoryType, ShipInventoryStock};
use nova_scenario::prelude::{
    lint_station_design, resolve_ship_design, GameShipDesigns, KnownSections, LintSeverity,
    ShipDesign, ShipDesignSource, StationDesign, StationDesignId, StationDesignPrototype,
};
use nova_ship::prelude::{GameSections, GameStyles};

use crate::{
    project::ids::design_id,
    scenario::{ship_design, HullForm, LoweredFleet, LoweredShip, SANDBOX_ID},
};

/// The credits a sandbox station spawn trades with: the base waystation's.
pub(crate) const CREDITS: u32 = 5_000;

/// The advancement a sandbox station spawn trades at: every part it builds may
/// be fired from its hold, so it crafts every recipe.
pub(crate) const ADVANCEMENT: f32 = 1.0;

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
/// The station holds every node of `research`.
pub(crate) fn station_design(
    ship: &LoweredShip,
    form: HullForm,
    research: &GameResearchTree,
) -> StationDesignPrototype {
    StationDesignPrototype {
        id: station_design_id(ship, form),
        name: ship.station_name(),
        about: ABOUT.to_string(),
        design: StationDesign {
            hull: ship_design(ship),
            // The whole tree: a station built here has no civilization to
            // draw a subset, and it builds every part a node opens.
            research: research.iter().map(|node| node.id.clone()).collect(),
        },
    }
}

/// Whether `held` is the design [`station_design`] writes for `ship`, as far as
/// a hull says: `research` follows the catalog, and a hand-written station
/// differs in what it says about itself long before that.
pub(crate) fn is_stock_station(held: &StationDesignPrototype, ship: &LoweredShip) -> bool {
    let hull = ShipDesign {
        presentation: held.design.hull.presentation.clone(),
        ..ship_design(ship)
    };
    held.name == ship.station_name()
        && held.about == ABOUT
        && format!("{:?}", held.design.hull) == format!("{hull:?}")
}

/// The catalogs a sandbox station spawn's opening stock is cut against.
#[derive(Clone, Copy)]
pub(crate) struct StationStock<'a> {
    /// Resolves the hull to measure its hold.
    pub(crate) sections: &'a GameSections,
    /// Weighs the stock.
    pub(crate) items: &'a GameItems,
}

impl StationStock<'_> {
    /// The trade goods a station spawn of `ship` opens with. A line is cut to
    /// the whole items that still fit, so the spawn never overfills the hold
    /// the lint checks it against.
    pub(crate) fn of(&self, ship: &LoweredShip) -> ShipInventoryStock {
        let (resolved, _) = resolve_ship_design(
            &ShipDesignSource::Inline(ship_design(ship)),
            &GameShipDesigns::default(),
            self.sections,
        );
        stock_within(u64::from(resolved.cargo_capacity_g()), self.items)
    }
}

/// Trade goods cut to the hull capacity, in category and catalog ID order.
fn stock_within(capacity_g: u64, items: &GameItems) -> ShipInventoryStock {
    let mut free_g = capacity_g;
    let mut lines = Vec::new();
    for (category, wanted) in [
        (ItemCategoryType::Repair, 8),
        (ItemCategoryType::Food, 20),
        (ItemCategoryType::Parts, 10),
    ] {
        for item in items
            .iter()
            .filter(|item| item.category == category && item.is_traded())
        {
            let id = item.id.clone();
            let fits = free_g / u64::from(item.mass_g.max(1));
            let count = u32::try_from(fits.min(u64::from(wanted))).unwrap_or(wanted);
            if count == 0 {
                continue;
            }
            free_g -= item.stack_mass_g(count);
            lines.push((id, count));
        }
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

    /// Hand `read` the catalogs a sandbox station spawn's stock is cut
    /// against, or empty ones in a rig that merged none.
    pub(crate) fn with_stock<R>(&self, read: impl FnOnce(StationStock<'_>) -> R) -> R {
        self.with(|sections, items, _, _| read(StationStock { sections, items }))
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
                    let design = station_design(ship, form, research);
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
                &station_design(ship, HullForm::Inline, research),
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
