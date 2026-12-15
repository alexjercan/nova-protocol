//! The load-time `.nova` gate.
//!
//! Before any verdict, each enabled bundle's dependency closure is compiled,
//! dressed and projected on its own, as `content lint` does. A fault charged
//! to the bundle refuses it like any other content error, so a broken mod is
//! taken out alone and the base `.nova` world still loads. The bundle's own
//! projected content joins the RON item rule, so RON content that names a
//! `.nova` item resolves at load as it does at lint.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use nova_lang::{ast::NovaFile, compile::ModPackage};
use nova_mod_format::deps::{topological_order, transitive_deps, DepGraph};
use nova_modding::prelude::{Content, BASE_MOD_ID};

use super::{nova, overrides};

/// One enabled bundle as the gate reads it.
pub(crate) struct GatePackage<'a> {
    /// Mod id.
    pub id: &'a str,
    /// The `.nova` namespace the mod owns.
    pub namespace: String,
    /// Declared dependencies. Every mod but the base game also depends on it.
    pub dependencies: &'a [String],
    /// Its parsed `.nova` files, in manifest order.
    pub nova: Vec<NovaFile>,
    /// The `.nova` files of the bundle that failed to load.
    pub missing: Vec<String>,
    /// Its RON content.
    pub ron: Vec<&'a Content>,
}

/// A fault and the mods it is charged to.
type Fault = (Vec<String>, String);

/// What the gate found: each bundle's own projected `.nova` content and each
/// refused bundle's faults.
#[derive(Default)]
pub(crate) struct GateOutcome {
    /// Projected `.nova` content, by the mod that declares it.
    pub projected: BTreeMap<String, Vec<Content>>,
    /// Faults, by the mod they are charged to.
    pub faults: BTreeMap<String, Vec<String>>,
}

/// Compiles, dresses and projects `packages` (in dependency order). Each
/// entry of the result is credited to the mod that declares it.
fn build(packages: &[&GatePackage<'_>]) -> Result<Vec<(String, Content)>, Vec<Fault>> {
    let missing: Vec<Fault> = packages
        .iter()
        .flat_map(|package| {
            package.missing.iter().map(|path| {
                (
                    vec![package.id.to_owned()],
                    format!("mod '{}' .nova file '{path}' failed to load", package.id),
                )
            })
        })
        .collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    let compile: Vec<ModPackage> = packages
        .iter()
        .map(|package| {
            let mut dependencies = package.dependencies.to_vec();
            if package.id != BASE_MOD_ID && !dependencies.iter().any(|dep| dep == BASE_MOD_ID) {
                dependencies.push(BASE_MOD_ID.to_owned());
            }
            ModPackage {
                id: package.id.to_owned(),
                namespace: package.namespace.clone(),
                dependencies,
                files: package.nova.clone(),
                external: package
                    .ron
                    .iter()
                    .filter_map(|item| item.external_declaration())
                    .collect(),
            }
        })
        .collect();
    let compiled = nova_lang::compile::compile_world(&compile).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| (vec![error.location().package.clone()], error.to_string()))
            .collect::<Vec<_>>()
    })?;
    let packs: Vec<overrides::OverridePack<'_>> = packages
        .iter()
        .map(|package| overrides::OverridePack {
            id: package.id,
            namespace: package.namespace.clone(),
            dependencies: package.dependencies,
            ron: package.ron.clone(),
        })
        .collect();
    let presentations =
        overrides::presentations(&packs, &nova::dressable(&compiled)).map_err(|faults| {
            faults
                .into_iter()
                .map(|fault| (vec![fault.pack], fault.message))
                .collect::<Vec<_>>()
        })?;
    let projection = nova::project(&compiled, &presentations)
        .map_err(|error| vec![(vec![error.source.package.clone()], error.message)])?;
    let overlays: Vec<overrides::NovaOverlay<'_>> = projection
        .content
        .iter()
        .map(|entry| overrides::NovaOverlay {
            package: &entry.source.package,
            content: &entry.content,
        })
        .collect();
    let faults: Vec<Fault> = overrides::cross_format_faults(&packs, &overlays)
        .into_iter()
        .map(|fault| {
            (
                vec![overlays[fault.nova].package.to_owned(), fault.ron_pack],
                fault.message,
            )
        })
        .collect();
    if !faults.is_empty() {
        return Err(faults);
    }
    Ok(projection
        .content
        .into_iter()
        .map(|entry| (entry.source.package.clone(), entry.content))
        .collect())
}

/// Gates every package on its own dependency closure. A fault is charged
/// only to the closure's own bundle; a fault of a dependency is charged when
/// that dependency's closure is gated.
///
/// Then the packages no fault refused compile together, so two mods that
/// each compile alone but compete (two unrelated overrides of one id) are
/// caught here and not in the published world. Each fault is charged to the
/// mod the compiler names, and the rest compile again without it.
pub(crate) fn gate(packages: &[GatePackage<'_>]) -> GateOutcome {
    let graph: DepGraph = packages
        .iter()
        .map(|package| (package.id.to_owned(), package.dependencies.to_vec()))
        .collect();
    let by_id: HashMap<&str, &GatePackage<'_>> = packages
        .iter()
        .map(|package| (package.id, package))
        .collect();
    let mut outcome = GateOutcome::default();
    for package in packages {
        let mut closure: BTreeSet<String> = transitive_deps(&graph, package.id)
            .unwrap_or_default()
            .into_iter()
            .collect();
        closure.insert(BASE_MOD_ID.to_owned());
        closure.insert(package.id.to_owned());
        let ids: Vec<String> = packages
            .iter()
            .map(|other| other.id.to_owned())
            .filter(|id| closure.contains(id))
            .collect();
        let ordered: Vec<&GatePackage<'_>> = topological_order(&ids, &graph)
            .order
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).copied())
            .collect();
        match build(&ordered) {
            Ok(content) => {
                let own: Vec<Content> = content
                    .into_iter()
                    .filter(|(owner, _)| owner == package.id)
                    .map(|(_, content)| content)
                    .collect();
                if !own.is_empty() {
                    outcome.projected.insert(package.id.to_owned(), own);
                }
            }
            Err(faults) => {
                let own: Vec<String> = faults
                    .into_iter()
                    .filter(|(owners, _)| owners.iter().any(|owner| owner == package.id))
                    .map(|(_, message)| message)
                    .collect();
                if !own.is_empty() {
                    outcome.faults.insert(package.id.to_owned(), own);
                }
            }
        }
    }
    let order = |ids: Vec<String>| -> Vec<&GatePackage<'_>> {
        topological_order(&ids, &graph)
            .order
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).copied())
            .collect()
    };
    // Each pass refuses at least one more package, so this ends.
    loop {
        let kept = order(
            packages
                .iter()
                .map(|package| package.id.to_owned())
                .filter(|id| !outcome.faults.contains_key(id))
                .collect(),
        );
        let Err(faults) = build(&kept) else {
            break;
        };
        let mut charged = false;
        for (owners, message) in faults {
            for owner in owners {
                if kept.iter().any(|package| package.id == owner) {
                    outcome
                        .faults
                        .entry(owner)
                        .or_default()
                        .push(message.clone());
                    charged = true;
                }
            }
        }
        if !charged {
            break;
        }
    }
    outcome
}
