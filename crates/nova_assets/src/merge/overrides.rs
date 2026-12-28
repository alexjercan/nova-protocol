//! Resolve presentations onto compiled gameplay in dependency order.

use std::collections::{BTreeMap, BTreeSet};

use nova_mod_format::deps::{transitive_deps, DepGraph};
use nova_modding::prelude::{ContentDeclarationType, BASE_MOD_ID};
use nova_scenario::prelude::{AsteroidPresentation, ShipPresentation};
use nova_ship::prelude::SectionPresentation;

/// One mod as presentation resolution sees it.
pub struct OverridePack<'a> {
    /// Mod id.
    pub id: &'a str,
    /// The `.nova` namespace the mod owns, which differs from its id when the
    /// id holds a `-`.
    pub namespace: String,
    /// Declared dependencies. Every mod but the base game also depends on it.
    pub dependencies: &'a [String],
    /// The mod's presentation content.
    pub content: Vec<&'a ContentDeclarationType>,
}

/// Every pack's transitive dependencies. Every mod but the base game also
/// depends on it.
fn ancestors<'a>(packs: &[OverridePack<'a>]) -> BTreeMap<&'a str, BTreeSet<String>> {
    let graph: DepGraph = packs
        .iter()
        .map(|pack| (pack.id.to_owned(), pack.dependencies.to_vec()))
        .collect();
    packs
        .iter()
        .map(|pack| {
            let mut deps: BTreeSet<String> = transitive_deps(&graph, pack.id)
                .unwrap_or_default()
                .into_iter()
                .collect();
            if pack.id != BASE_MOD_ID {
                deps.insert(BASE_MOD_ID.to_owned());
            }
            (pack.id, deps)
        })
        .collect()
}

/// The gameplay declaration a presentation describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentationTargetType {
    /// A `.nova` section, dressed by a [`SectionPresentation`].
    Section,
    /// A `.nova` asteroid, dressed by an [`AsteroidPresentation`].
    Asteroid,
    /// A .nova ship, dressed by a ship presentation.
    Ship,
    /// A .nova station, dressed by a station presentation.
    Station,
}

impl PresentationTargetType {
    /// The word for the dressed declaration in fault messages and codes.
    pub fn noun(self) -> &'static str {
        match self {
            Self::Section => "section",
            Self::Asteroid => "asteroid",
            Self::Ship => "ship",
            Self::Station => "station",
        }
    }

    /// The `.nova` declarations this target type names, for the orphan fault.
    fn declarations(self) -> &'static str {
        match self {
            Self::Section => "section",
            Self::Asteroid => "asteroid",
            Self::Ship => "ship",
            Self::Station => "station",
        }
    }

    /// The presentation of this target type, if `item` is one.
    pub fn presentation_id(self, item: &ContentDeclarationType) -> Option<&str> {
        match (self, item) {
            (Self::Section, ContentDeclarationType::SectionPresentation(presentation)) => {
                Some(&presentation.id)
            }
            (Self::Asteroid, ContentDeclarationType::AsteroidPresentation(presentation)) => {
                Some(&presentation.id)
            }
            (Self::Ship, ContentDeclarationType::ShipPresentation(presentation))
            | (Self::Station, ContentDeclarationType::StationPresentation(presentation)) => {
                Some(&presentation.id)
            }
            _ => None,
        }
    }
}

/// A presentation the resolution refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresentationFault {
    /// The mod that declares the refused presentation. Of colliding mods,
    /// the first in load order.
    pub pack: String,
    /// What the presentation dresses.
    pub target: PresentationTargetType,
    /// The section, asteroid, ship or station id it dresses.
    pub id: String,
    /// `ERR[<code>]: <message>`.
    pub message: String,
}

/// The `.nova` declarations a presentation may dress.
#[derive(Default)]
pub struct NovaDressable<'w> {
    /// `.nova` section ids.
    pub sections: BTreeSet<&'w str>,
    /// `.nova` asteroid ids.
    pub asteroids: BTreeSet<&'w str>,
    /// .nova ship IDs.
    pub ships: BTreeSet<&'w str>,
    /// .nova station IDs.
    pub stations: BTreeSet<&'w str>,
}

/// The effective presentation of each `.nova` section, asteroid, ship and
/// station, keyed by its id.
#[derive(Default)]
pub struct Presentations<'a> {
    /// Section presentations by section id.
    pub sections: BTreeMap<&'a str, &'a SectionPresentation>,
    /// Asteroid presentations by asteroid id.
    pub asteroids: BTreeMap<&'a str, &'a AsteroidPresentation>,
    /// Ship presentations by ship ID.
    pub ships: BTreeMap<&'a str, &'a ShipPresentation>,
    /// Station presentations by station ID.
    pub stations: BTreeMap<&'a str, &'a ShipPresentation>,
}

/// Resolves the presentation of each `.nova` section, asteroid, ship and
/// station.
///
/// A presentation resolves in dependency order like any presentation asset: of the
/// mods that dress one id, the one that depends on all the others wins.
/// Absence is the projection's fault (`missing_<target>_presentation`), not
/// this one's.
///
/// # Errors
/// Every presentation fault, with `<target>` `section`, `asteroid`, `ship` or `station`:
/// - One mod dresses an id twice: `duplicate_<target>_presentation`.
/// - A mod dresses an id in a namespace it neither owns nor depends on:
///   `foreign_<target>_presentation`.
/// - No mod that dresses an id depends on all the others:
///   `<target>_presentation_collision`.
/// - No `.nova` declaration has the id: `orphan_<target>_presentation`.
pub fn presentations<'a>(
    packs: &[OverridePack<'a>],
    nova: &NovaDressable<'_>,
) -> Result<Presentations<'a>, Vec<PresentationFault>> {
    let ancestors = ancestors(packs);
    let mut faults = Vec::new();
    let sections = resolve(
        packs,
        &ancestors,
        PresentationTargetType::Section,
        &nova.sections,
        |item| match item {
            ContentDeclarationType::SectionPresentation(presentation) => Some(&**presentation),
            _ => None,
        },
        &mut faults,
    );
    let asteroids = resolve(
        packs,
        &ancestors,
        PresentationTargetType::Asteroid,
        &nova.asteroids,
        |item| match item {
            ContentDeclarationType::AsteroidPresentation(presentation) => Some(presentation),
            _ => None,
        },
        &mut faults,
    );
    let ships = resolve(
        packs,
        &ancestors,
        PresentationTargetType::Ship,
        &nova.ships,
        |item| match item {
            ContentDeclarationType::ShipPresentation(presentation) => Some(&**presentation),
            _ => None,
        },
        &mut faults,
    );
    let stations = resolve(
        packs,
        &ancestors,
        PresentationTargetType::Station,
        &nova.stations,
        |item| match item {
            ContentDeclarationType::StationPresentation(presentation) => Some(&**presentation),
            _ => None,
        },
        &mut faults,
    );
    if faults.is_empty() {
        Ok(Presentations {
            sections,
            asteroids,
            ships,
            stations,
        })
    } else {
        Err(faults)
    }
}

/// Resolves the presentations of one target type; see [`presentations`].
fn resolve<'a, T>(
    packs: &[OverridePack<'a>],
    ancestors: &BTreeMap<&'a str, BTreeSet<String>>,
    target: PresentationTargetType,
    nova_ids: &BTreeSet<&str>,
    presentation: impl Fn(&'a ContentDeclarationType) -> Option<&'a T>,
    faults: &mut Vec<PresentationFault>,
) -> BTreeMap<&'a str, &'a T> {
    let noun = target.noun();
    let declarations = target.declarations();
    let depends = |pack: &str, on: &str| ancestors.get(pack).is_some_and(|deps| deps.contains(on));
    let owners: BTreeMap<&str, &str> = packs
        .iter()
        .map(|pack| (pack.namespace.as_str(), pack.id))
        .collect();
    let mut fault = |pack: &str, id: &str, message: String| {
        faults.push(PresentationFault {
            pack: pack.to_owned(),
            target,
            id: id.to_owned(),
            message,
        });
    };
    let mut declared: BTreeMap<&'a str, Vec<(&'a str, &'a T)>> = BTreeMap::new();
    for pack in packs {
        let mut own = BTreeSet::new();
        for &item in &pack.content {
            let Some(dressing) = presentation(item) else {
                continue;
            };
            let id = item.id();
            if !own.insert(id) {
                fault(
                    pack.id,
                    id,
                    format!(
                        "ERR[duplicate_{noun}_presentation]: mod `{}` dresses {noun} `{id}` twice",
                        pack.id
                    ),
                );
                continue;
            }
            if let Some((namespace, _)) = id.split_once('/') {
                let owner = owners.get(namespace).copied();
                if namespace != pack.namespace
                    && !owner.is_some_and(|owner| depends(pack.id, owner))
                {
                    fault(
                        pack.id,
                        id,
                        format!(
                            "ERR[foreign_{noun}_presentation]: mod `{}` dresses {noun} `{id}` of \
                             namespace `{namespace}` but does not depend on mod `{}`",
                            pack.id,
                            owner.unwrap_or(namespace)
                        ),
                    );
                    continue;
                }
            }
            if !nova_ids.contains(id) {
                fault(
                    pack.id,
                    id,
                    format!(
                        "ERR[orphan_{noun}_presentation]: mod `{}` dresses {noun} `{id}`, which \
                         no .nova {declarations} declares",
                        pack.id
                    ),
                );
                continue;
            }
            declared.entry(id).or_default().push((pack.id, dressing));
        }
    }
    let mut resolved = BTreeMap::new();
    for (id, declarers) in declared {
        let winner = declarers.iter().find(|(pack, _)| {
            declarers
                .iter()
                .all(|(other, _)| other == pack || depends(pack, other))
        });
        match winner {
            Some((_, dressing)) => {
                resolved.insert(id, *dressing);
            }
            None => fault(
                declarers[0].0,
                id,
                format!(
                    "ERR[{noun}_presentation_collision]: {noun} `{id}` is dressed by unrelated \
                     mods {} (add a dependency to override)",
                    // The mods no other declarer depends on: the ones a
                    // dependency would have to order.
                    declarers
                        .iter()
                        .filter(|(pack, _)| {
                            !declarers
                                .iter()
                                .any(|(other, _)| other != pack && depends(other, pack))
                        })
                        .map(|(pack, _)| format!("`{pack}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ),
        }
    }
    resolved
}
