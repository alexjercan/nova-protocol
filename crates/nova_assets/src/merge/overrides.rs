//! The cross-format override rule: RON and `.nova` content resolve in one
//! dependency order.
//!
//! A `.nova` declaration wins an id only over RON declarations of mods it
//! depends on. The compiled `.nova` world is read at runtime beside the
//! registries (prices, cargo rolls, hull repairs, research), so a RON
//! declaration may not replace a `.nova` one: the two would disagree. Two
//! unrelated mods that declare one id in different formats compete, and the
//! rule refuses them rather than let the load order pick. RON against RON and
//! `.nova` against `.nova` keep their own rules (the item gate and the `.nova`
//! linker).

use std::collections::{BTreeMap, BTreeSet};

use nova_mod_format::deps::{transitive_deps, DepGraph};
use nova_modding::prelude::{Content, BASE_MOD_ID};

/// One mod as the cross-format rule sees it.
pub struct OverridePack<'a> {
    /// Mod id.
    pub id: &'a str,
    /// Declared dependencies. Every mod but the base game also depends on it.
    pub dependencies: &'a [String],
    /// The mod's RON content.
    pub ron: Vec<&'a Content>,
}

/// One effective `.nova` content item and the mod the linker credits with it.
pub struct NovaOverlay<'a> {
    /// Credited mod id.
    pub package: &'a str,
    /// Projected content.
    pub content: &'a Content,
}

/// A `.nova` item the cross-format rule refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrossFormatFault {
    /// Index of the refused item in the `.nova` slice.
    pub nova: usize,
    /// The mod whose RON declaration takes part.
    pub ron_pack: String,
    /// `ERR[<code>]: <message>`.
    pub message: String,
}

/// Every pair of a `.nova` item and a RON item of the same kind and id that
/// the dependency order does not resolve to the `.nova` one.
///
/// - One mod in both formats: `cross_format_duplicate`.
/// - The RON mod depends on the `.nova` mod: `ron_overrides_nova`.
/// - Neither depends on the other: `id_collision`.
pub fn cross_format_faults(
    packs: &[OverridePack<'_>],
    nova: &[NovaOverlay<'_>],
) -> Vec<CrossFormatFault> {
    let graph: DepGraph = packs
        .iter()
        .map(|pack| (pack.id.to_owned(), pack.dependencies.to_vec()))
        .collect();
    let ancestors: BTreeMap<&str, BTreeSet<String>> = packs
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
        .collect();
    let depends = |pack: &str, on: &str| ancestors.get(pack).is_some_and(|deps| deps.contains(on));

    let mut ron: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for pack in packs {
        for item in &pack.ron {
            let declarers = ron.entry((item.kind(), item.id())).or_default();
            if !declarers.contains(&pack.id) {
                declarers.push(pack.id);
            }
        }
    }

    let mut faults = Vec::new();
    for (index, overlay) in nova.iter().enumerate() {
        let (kind, id) = (overlay.content.kind(), overlay.content.id());
        let package = overlay.package;
        for ron_pack in ron.get(&(kind, id)).into_iter().flatten().copied() {
            let message = if ron_pack == package {
                format!(
                    "ERR[cross_format_duplicate]: mod `{package}` declares {kind} `{id}` in both \
                     .nova and RON"
                )
            } else if depends(package, ron_pack) {
                continue;
            } else if depends(ron_pack, package) {
                format!(
                    "ERR[ron_overrides_nova]: RON {kind} `{id}` of mod `{ron_pack}` overrides the \
                     .nova declaration of mod `{package}`; only .nova may override .nova"
                )
            } else {
                format!(
                    "ERR[id_collision]: {kind} `{id}` is declared by unrelated mods `{package}` \
                     (.nova) and `{ron_pack}` (RON) (add a dependency to override)"
                )
            };
            faults.push(CrossFormatFault {
                nova: index,
                ron_pack: ron_pack.to_owned(),
                message,
            });
        }
    }
    faults
}
