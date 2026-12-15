//! The content MERGE: flatten every enabled bundle's `Content` in dependency
//! order and overlay it by id into the game's registries (`GameSections`,
//! `GameShipDesigns`, `GameScenarios`, `GameCampaigns`, `GameStyles`,
//! `GameItems`, `GameStationDesigns`, `GameStartRoles`, `GameCargoTables`,
//! `GameRecipes`, `GameConsumables`, `GameResearchTree`,
//! `GameEncounters`, `GameMusicTracks`), linting the result
//! as it goes.

/// Glob-import surface: `use nova_assets::merge::prelude::*` re-exports the
/// public API of this module.
pub mod prelude {
    pub use super::{
        merge_bundles, register_bundles, ContentCatalogDigest, LoadedSectionPack,
        LoadedSectionPacks, MergeOutcome, NOVA_WORLD_ISSUES_KEY,
    };
}

/// Key under which `.nova` world compilation errors are recorded in
/// [`nova_scenario::prelude::ContentIssues`].
pub const NOVA_WORLD_ISSUES_KEY: &str = "nova_world";

mod canonical;
pub(crate) mod lift;
pub(crate) mod nova;
mod nova_gate;
pub(crate) mod overrides;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use bevy::prelude::*;
use nova_gameplay::prelude::{
    CargoDesign, ConsumableDesign, ConsumableType, EncounterDesign, Fnv64, GameCargoConsts,
    GameCargoTables, GameConsumables, GameEncounters, GameHullRepairs, GameItems, GameJobDesigns,
    GameNovaWorld, GamePricingConsts, GameRecipes, GameResearchTree, GameSalvageConsts, GameStates,
    ItemCategoryType, ItemDesign, ItemDesignId, JobDesign, RecipeDesign, ResearchNodeDesign,
};
use nova_modding::prelude::{
    BundleAsset, Content, ContentAsset, InstalledCatalog, NovaFileAsset, BASE_MOD_ID,
};
use nova_scenario::prelude::{
    GameCampaigns, GameMusicTracks, GameScenarios, GameShipDesigns, GameStartRoles,
    GameStationDesigns, GlobalEventHandlers, MusicTrackDesign, NewGameStart, RockDesigns,
    ScenarioConfig, SectionSource, ShipDesignPrototype, StartRole, StationDesignPrototype,
    TrainingStart,
};
use nova_ship::prelude::*;
use nova_training::prelude::{Lesson, LessonSeverity, TrainingCatalog};
use nova_ui::theme::{GameUiThemes, UiThemeConfig};

use crate::{
    collections::GameAssets,
    mod_refs,
    mod_set::{enabled_bundles, shadows_shipped, DownloadedMods, EnabledMods},
    safe_mode::{catalog_bundle, FatalAssetFailure, ModQuarantine, OptionalBundles},
};

/// Route every ENABLED cataloged bundle's content into the id-keyed game registries,
/// with load-order overlay.
///
/// It walks the catalog in order, keeps the entries whose id is in [`EnabledMods`]
/// (base first, by catalog order), flattens each kept bundle's content (in manifest
/// order, across its content files), and hands the whole ordered list to
/// [`merge_bundles`]. A LATER (mod) bundle wins on an id collision with the base
/// (load-order overlay); a duplicate id WITHIN one bundle is a conflict, logged and
/// skipped. The registries are always inserted (empty if nothing enabled/loaded).
/// [`LoadedSectionPacks`] is inserted only over a loaded catalog whose content
/// has a canonical form and whose `.nova` files, if any, loaded and compiled,
/// and removed otherwise.
///
/// The catalog is part of the `GameAssets` collection, but it visits only its
/// MANDATORY bundle (the base game's) as a dependency, so what the collection
/// gates on is the base content alone. The OPTIONAL cataloged bundles load
/// beside it (`crate::safe_mode`) and are settled before this first runs in
/// `Processing`; a bundle that is still in flight, or that safe mode quarantined,
/// is warned about and skipped (never a panic). Re-runs whenever the installed
/// set changes, so a menu toggle applies live and a late bundle merges when it
/// lands.
///
/// ENABLED DOWNLOADED bundles ([`DownloadedMods`]) merge AFTER the shipped ones,
/// in cache-index order, through the same overlay rules. They sit outside the
/// collection gate (loaded async via `mods://`), so a still-loading bundle is
/// skipped with a warning;
/// [`mark_installed_bundles_loaded`](crate::mark_installed_bundles_loaded)
/// re-triggers this system when the load lands, and a `DownloadedMods` change
/// (install/uninstall) re-triggers it too.
///
/// Every section a loaded enabled bundle carries passes
/// [`lint_section_config`](nova_scenario::prelude::lint_section_config), and
/// every ship design it carries passes
/// [`section_id_errors`](nova_scenario::prelude::section_id_errors), and every
/// inline section of its ships and station hulls passes
/// [`lint_strip_keep`](nova_scenario::prelude::lint_strip_keep), and every
/// bundle passes the item and recipe rule
/// ([`item_pack_faults`](crate::items::item_pack_faults)), before anything is
/// published, used or not, and the finding is charged to the bundle that
/// authored it. Two unrelated bundles that define one item id are both
/// charged. An error in the base bundle refuses the load: it
/// inserts [`FatalAssetFailure`] and publishes nothing. An error in any other
/// bundle quarantines that whole mod and every enabled mod that depends on it,
/// and this pass merges without them - so no registry ever holds an invalid
/// section, a design with a reserved or duplicate section id or an inline
/// section that keeps a part it does not name, and no ship
/// resolves against a prototype or a design its mod took away.
///
/// In [`GameStates::Playing`] a mod this gate would refuse, invalid or
/// depending on a disabled mod, refuses the load like the base does: the
/// running scenario spawned from the published catalog, and taking a mod away
/// under it would leave it partial.
pub fn register_bundles(
    mut commands: Commands,
    game_state: Res<State<GameStates>>,
    game_assets: Res<GameAssets>,
    mut enabled: ResMut<EnabledMods>,
    mut quarantine: ResMut<ModQuarantine>,
    downloaded: Res<DownloadedMods>,
    optional: Res<OptionalBundles>,
    catalogs: Res<Assets<InstalledCatalog>>,
    bundles: Res<Assets<BundleAsset>>,
    contents: Res<Assets<ContentAsset>>,
    nova_files: Res<Assets<NovaFileAsset>>,
) {
    let catalog = catalogs.get(&game_assets.catalog);
    if catalog.is_none() {
        error!("register_bundles: the mods catalog was not loaded; registering nothing");
    }
    // The merge SAYS what the walk below drops: the cache index is downloaded
    // input, and a mod that vanishes without a word reaches the player as
    // missing content. `build_mod_catalog` hides the same records from the rows.
    for m in &downloaded.0 {
        if enabled.0.contains(&m.record.id)
            && catalog.is_some_and(|shipped| shadows_shipped(shipped, &m.record.id))
        {
            warn!(
                "register_bundles: downloaded mod '{}' shadows a shipped mod id; \
                 skipping the downloaded copy",
                m.record.id
            );
        }
    }
    // Enabled (id, bundle) pairs in merge order - catalog order (base first)
    // then downloaded order, the stable tiebreak the dependency sort keeps
    // below. `mod_set::enabled_bundles` owns that walk, so the merge, the mods
    // rows and the editor's asset index cannot disagree about what is active.
    //
    // The walk reads a snapshot of the enabled set, because the section gate
    // below takes refused mods out of the live one.
    let enabled_now = enabled.clone();
    // The `.nova` namespace each mod owns, from install metadata, never from
    // the mod's own files.
    let namespaces: HashMap<&str, String> = downloaded
        .0
        .iter()
        .map(|m| (m.record.id.as_str(), m.record.owned_namespace()))
        .collect();
    let namespace_of = |id: &str| {
        namespaces
            .get(id)
            .cloned()
            .unwrap_or_else(|| crate::mod_cache::package_namespace(id))
    };
    let mut ordered: Vec<(&str, &Handle<BundleAsset>)> = Vec::new();
    for active in enabled_bundles(
        catalog,
        Some(&optional),
        Some(&downloaded),
        Some(&enabled_now),
    ) {
        // An OPTIONAL entry reads through its runtime load, which - like a
        // downloaded bundle - may still be in flight or may have failed and
        // been quarantined. Both are handled below by the same loaded-or-skip
        // rule; only `base` is guaranteed here.
        let Some(handle) = active.bundle else {
            warn!(
                "register_bundles: mod '{}' is enabled but its bundle has not started \
                 loading; it merges when the load completes",
                active.id
            );
            continue;
        };
        // Unlike the shipped entries (gated loaded by the collection), a
        // downloaded bundle may still be in flight; skipping it here is a
        // TRANSIENT state, not the shared "somehow not loaded" error below -
        // the loaded-event re-run merges it in.
        if active.downloaded && !bundles.contains(handle) {
            warn!(
                "register_bundles: downloaded mod '{}' is enabled but its bundle has not \
                 loaded yet; it merges when the load completes",
                active.id
            );
            continue;
        }
        ordered.push((active.id, handle));
    }

    // The section gate. It runs before the dependency graph and the flatten,
    // so a refused mod is out of this pass entirely: its refs resolve nowhere
    // and its content reaches no registry.
    let base_ids: HashSet<&str> = catalog
        .into_iter()
        .flat_map(|catalog| catalog.entries.iter())
        .filter(|entry| entry.decl.base)
        .map(|entry| entry.decl.id.as_str())
        .collect();
    let summary = |errors: &[nova_scenario::prelude::LintIssue]| match errors.len() {
        1 => errors[0].message.clone(),
        n => format!("{} (+{} more)", errors[0].message, n - 1),
    };
    // The `.nova` gate: each bundle's dependency closure compiles on its own,
    // as `content lint` does. Its faults join the bundle's errors below, and
    // its projected `.nova` content joins the item rule.
    let gate_packages: Vec<nova_gate::GatePackage<'_>> = ordered
        .iter()
        .filter_map(|(mod_id, handle)| {
            let bundle = bundles.get(*handle)?;
            let mut nova = Vec::with_capacity(bundle.nova_files.len());
            let mut missing = Vec::new();
            for nova_handle in &bundle.nova_files {
                match nova_files.get(nova_handle) {
                    Some(asset) => nova.push(asset.0.clone()),
                    None => missing.push(
                        nova_handle
                            .path()
                            .map_or_else(|| "<unknown>".to_string(), ToString::to_string),
                    ),
                }
            }
            Some(nova_gate::GatePackage {
                id: mod_id,
                namespace: namespace_of(mod_id),
                dependencies: &bundle.meta.dependencies,
                nova,
                missing,
                ron: bundle
                    .content
                    .iter()
                    .filter_map(|handle| contents.get(handle))
                    .flat_map(|content| content.0.iter())
                    .collect(),
            })
        })
        .collect();
    let mut gate = nova_gate::gate(&gate_packages);
    // The item rule judges every loaded bundle at once: whether two packs may
    // define one item depends on both, never on which loaded first.
    // Recipes are judged with the items: a pack that replaces an item can
    // make another pack's recipe pay.
    let item_packs: Vec<crate::items::ItemPack> = ordered
        .iter()
        .filter_map(|(mod_id, handle)| {
            let bundle = bundles.get(*handle)?;
            let content: Vec<&Content> = bundle
                .content
                .iter()
                .filter_map(|handle| contents.get(handle))
                .flat_map(|content| content.0.iter())
                .chain(gate.projected.get(*mod_id).into_iter().flatten())
                .collect();
            Some(crate::items::ItemPack {
                id: mod_id,
                dependencies: &bundle.meta.dependencies,
                items: content
                    .iter()
                    .filter_map(|item| match item {
                        Content::Item(design) => Some(design),
                        _ => None,
                    })
                    .collect(),
                recipes: content
                    .iter()
                    .filter_map(|item| match item {
                        Content::Recipe(design) => Some(design),
                        _ => None,
                    })
                    .collect(),
                consumables: content
                    .iter()
                    .filter_map(|item| match item {
                        Content::Consumable(design) => Some(design),
                        _ => None,
                    })
                    .collect(),
                research_nodes: content
                    .iter()
                    .filter_map(|item| match item {
                        Content::ResearchNode(design) => Some(design),
                        _ => None,
                    })
                    .collect(),
                encounters: content
                    .iter()
                    .filter_map(|item| match item {
                        Content::Encounter(design) => Some(design),
                        _ => None,
                    })
                    .collect(),
                music_tracks: content
                    .iter()
                    .filter_map(|item| match item {
                        Content::MusicTrack(design) => Some(design),
                        _ => None,
                    })
                    .collect(),
                sections: content
                    .iter()
                    .filter_map(|item| match item {
                        Content::Section(config) => Some(config.as_ref()),
                        _ => None,
                    })
                    .collect(),
            })
        })
        .collect();
    let mut item_faults = if item_packs.is_empty() {
        BTreeMap::new()
    } else {
        crate::items::item_pack_faults(&item_packs)
    };
    // Every bundle is checked before any verdict, so a refused base changes no
    // mod: the run ends, and nothing about the enabled set is persisted.
    let mut base_errors = Vec::new();
    let mut invalid_mods = Vec::new();
    for (mod_id, handle) in &ordered {
        let Some(bundle) = bundles.get(*handle) else {
            continue;
        };
        let mut errors = section_errors(mod_id, bundle, &contents);
        errors.extend(
            gate.faults
                .remove(*mod_id)
                .into_iter()
                .flatten()
                .map(|message| nova_scenario::prelude::LintIssue {
                    severity: nova_scenario::prelude::LintSeverity::Error,
                    scenario: mod_id.to_string(),
                    message,
                }),
        );
        errors.extend(
            item_faults
                .remove(*mod_id)
                .into_iter()
                .flatten()
                .map(|message| nova_scenario::prelude::LintIssue {
                    severity: nova_scenario::prelude::LintSeverity::Error,
                    scenario: mod_id.to_string(),
                    message,
                }),
        );
        if errors.is_empty() {
            continue;
        }
        if base_ids.contains(mod_id) {
            base_errors.extend(errors);
        } else {
            invalid_mods.push((*mod_id, summary(&errors)));
        }
    }
    if !base_errors.is_empty() {
        for issue in &base_errors {
            error!(
                "register_bundles: base content lint [Error]: {}",
                issue.message
            );
        }
        // Nothing is published, and `fail_refused_content` ends the run. The
        // last good registries stay in the world, but `Failed` is terminal and
        // runs no merge and no screen that reads them.
        commands.insert_resource(FatalAssetFailure {
            detail: format!(
                "The base game's content is invalid: {}. The installation is damaged.",
                summary(&base_errors)
            ),
            boot: false,
        });
        return;
    }
    // A mod that declares a dependency safe mode took away this episode, or
    // is taking away in this pass, goes with it, to a fixed point: its ships
    // name the dependency's sections, and without them they would spawn as
    // partial hulls.
    let mut stranded: Vec<(&str, String)> = Vec::new();
    let refusing = |id: &str, stranded: &[(&str, String)]| {
        invalid_mods.iter().any(|(m, _)| *m == id) || stranded.iter().any(|(m, _)| *m == id)
    };
    loop {
        let next = ordered.iter().find_map(|(mod_id, handle)| {
            if refusing(mod_id, &stranded) {
                return None;
            }
            let bundle = bundles.get(*handle)?;
            bundle
                .meta
                .dependencies
                .iter()
                .find(|dep| {
                    refusing(dep, &stranded) || quarantine.disabled.iter().any(|m| &m.id == *dep)
                })
                .map(|dep| {
                    (
                        *mod_id,
                        format!("it depends on mod '{dep}', which safe mode disabled"),
                    )
                })
        });
        let Some(next) = next else {
            break;
        };
        stranded.push(next);
    }
    if *game_state.get() == GameStates::Playing && !(invalid_mods.is_empty() && stranded.is_empty())
    {
        let refusals: Vec<String> = invalid_mods
            .iter()
            .chain(&stranded)
            .map(|(mod_id, reason)| format!("mod '{mod_id}': {reason}"))
            .collect();
        for refusal in &refusals {
            error!("register_bundles: mod refused during a scenario: {refusal}");
        }
        // Checked for every mod, new downloads too: a mod the scenario does
        // not use cannot be told apart here from one it does.
        commands.insert_resource(FatalAssetFailure {
            detail: format!(
                "Mod content was refused while a scenario was running: {}. \
                 Safe mode cannot disable a mod during a scenario.",
                refusals.join("; ")
            ),
            boot: false,
        });
        return;
    }
    let mut refused: HashSet<&str> = HashSet::new();
    for (mod_id, reason) in invalid_mods {
        warn!("safe mode: mod '{mod_id}' is disabled because its content is invalid: {reason}");
        quarantine.record(mod_id, reason);
        refused.insert(mod_id);
    }
    for (mod_id, reason) in stranded {
        warn!("safe mode: mod '{mod_id}' is disabled because {reason}");
        quarantine.record(mod_id, reason);
        refused.insert(mod_id);
    }
    for mod_id in &refused {
        // Removed even when the episode already recorded the id: a player may
        // switch a refused mod back on, and it is refused again.
        enabled.0.remove(*mod_id);
    }
    ordered.retain(|(mod_id, _)| !refused.contains(mod_id));

    // Dependency-respecting merge order: a mod's Content overlays its
    // dependencies' (last-wins by id), so a dependency must merge BEFORE its
    // dependents. Build the id->deps graph from the loaded bundles' meta and
    // topologically sort, keeping the catalog-then-download order as the stable
    // tiebreak. `base` is implicit (first in catalog order, no incoming edges)
    // so it stays first. A cycle - which the portal generator rejects at
    // publish, but a hand-installed set could carry - warns and falls back to
    // input order.
    //
    // The graph only carries edges for bundles that are LOADED (`bundles.get`);
    // an enabled dependent whose bundle is still loading contributes no edges and
    // may briefly merge before its dependency, but that is transient - the
    // loaded-event re-run of this system (above) rebuilds with the full graph.
    let graph: nova_mod_format::deps::DepGraph = ordered
        .iter()
        .filter_map(|(id, handle)| {
            bundles
                .get(*handle)
                .map(|b| (id.to_string(), b.meta.dependencies.clone()))
        })
        .collect();
    let ids: Vec<String> = ordered.iter().map(|(id, _)| id.to_string()).collect();
    let topo = nova_mod_format::deps::topological_order(&ids, &graph);
    if topo.cycle {
        warn!(
            "register_bundles: a dependency cycle among enabled mods prevents a full \
             topological order; merging the cyclic mods in catalog order"
        );
    }
    // `ordered`'s ids are unique (a downloaded id that shadows a shipped one is
    // skipped above), so this id->handle map never drops a bundle.
    let by_id: HashMap<&str, &Handle<BundleAsset>> =
        ordered.iter().map(|(id, h)| (*id, *h)).collect();
    // So a bundle or content file that fails to load can name the mod it
    // belongs to.
    let bundle_handles: Vec<(&str, &Handle<BundleAsset>)> = topo
        .order
        .iter()
        .filter_map(|id| by_id.get(id.as_str()).map(|handle| (id.as_str(), *handle)))
        .collect();

    // Flatten each enabled bundle into its ordered `Content` items (missing
    // content is logged and skipped), rewriting the bundle's resource refs -
    // `self:/` against its own folder and `dep:/<id>/` against a declared
    // dependency's folder. Items are OWNED because the rewrite produces new
    // configs. Kept as one Vec per bundle so `merge_bundles` can tell
    // intra-bundle duplicates from cross-bundle overlay.
    //
    // A ref that names no declared resource (a `self:/` file the mod does not
    // ship, or a `dep:/` file/dependency it may not reach) is recorded as an
    // Error content issue against the owning item's id - section, scenario or
    // campaign alike (below) - so the runtime gate refuses it, mirroring the
    // portal generator's and static lint's checks.
    // The topological order guarantees a dependency is flattened before its
    // dependents, so its `resource_base`/`resources` are already loaded here.
    let mut bundle_items: Vec<LoadedBundle<'_>> = Vec::new();
    let mut undeclared_ref_issues: Vec<(String, String)> = Vec::new();
    // Each bundle's declared and available dependencies, kept so its projected
    // `.nova` content resolves refs in the same scope as its RON content.
    let mut ref_deps: HashMap<&str, (HashSet<String>, HashMap<String, mod_refs::DepRef<'_>>)> =
        HashMap::new();
    for (mod_id, bundle_handle) in bundle_handles {
        let Some(bundle) = bundles.get(bundle_handle) else {
            // WARN, not ERROR: an optional bundle that has not settled yet is a
            // transient state. The change-driven re-merge registers it as soon
            // as it lands, and safe mode quarantines it if it never does.
            warn!(
                "register_bundles: mod '{mod_id}' has no loaded bundle asset; skipping it \
                 (the other bundles still register)"
            );
            continue;
        };
        // The owning bundle's resolution context: its own folder + the DECLARED
        // dependencies whose bundles are enabled+loaded (looked up in the merge
        // set `by_id`), PLUS `base` (the implicit universal `dep://base` target).
        // A declared dep absent here is unavailable, so a `dep://` to it is a
        // violation.
        let declared_deps: HashSet<String> = bundle.meta.dependencies.iter().cloned().collect();
        let mut dep_refs: HashMap<String, mod_refs::DepRef> = HashMap::new();
        // `base` is always enabled (the `base: true` catalog entry) and in `by_id`;
        // supply it so `dep://base/X` resolves and is membership-checked without a
        // `meta.dependencies` entry. Any explicit `base` in `meta.dependencies` is
        // subsumed here (and skipped below).
        if let Some(base_bundle) = by_id.get(BASE_MOD_ID).and_then(|h| bundles.get(*h)) {
            dep_refs.insert(
                BASE_MOD_ID.to_string(),
                mod_refs::DepRef {
                    base: Some(base_bundle.resource_base.as_str()),
                    resources: Some(base_bundle.resources.as_slice()),
                },
            );
        }
        for dep_id in &bundle.meta.dependencies {
            if dep_id == BASE_MOD_ID {
                continue;
            }
            if let Some(dep_bundle) = by_id.get(dep_id.as_str()).and_then(|h| bundles.get(*h)) {
                dep_refs.insert(
                    dep_id.clone(),
                    mod_refs::DepRef {
                        base: Some(dep_bundle.resource_base.as_str()),
                        resources: Some(dep_bundle.resources.as_slice()),
                    },
                );
            }
        }
        let scope = mod_refs::RefScope {
            self_base: &bundle.resource_base,
            self_resources: &bundle.resources,
            declared_deps: &declared_deps,
            deps: &dep_refs,
        };

        let mut items: Vec<Content> = Vec::new();
        for content_handle in &bundle.content {
            let Some(content) = contents.get(content_handle) else {
                let path = content_handle
                    .path()
                    .map_or_else(|| "<unknown>".to_string(), ToString::to_string);
                error!(
                    "register_bundles: mod '{mod_id}' content '{path}' did not load (the \
                     loader error above says why); skipping it (the other content still \
                     registers). A downloaded mod that no longer parses was built for an \
                     older game version: update it in Mods > Explore."
                );
                continue;
            };
            for item in &content.0 {
                for message in mod_refs::resource_ref_violations(item, &scope) {
                    error!("register_bundles: content {message}");
                    // Every kind, not just scenarios: a section or campaign
                    // with a bad ref was logged and merged anyway, so the
                    // runtime gate never saw it.
                    undeclared_ref_issues.push((item.id().to_string(), message));
                }
                items.push(mod_refs::rewrite_refs(item, &scope));
            }
        }
        bundle_items.push((mod_id, bundle, items));
        ref_deps.insert(mod_id, (declared_deps, dep_refs));
    }

    let mut outcome = merge_bundles(bundle_items.iter().map(|(_, _, items)| items.iter()));
    for conflict in &outcome.conflicts {
        error!("register_bundles: {conflict}");
    }
    // The New Game start, the Basic Training start and the rock design
    // defaults come from the BASE bundle's manifest and ONLY from it: any
    // other bundle declaring one - shipped or downloaded - is warned about and
    // ignored, so a mod can never redirect them. A mod changes a default rock
    // by overriding the named design, by the usual namespace rule.
    let mut new_game: Option<String> = None;
    let mut training: Option<String> = None;
    let mut rock_ids: Option<nova_modding::prelude::RockDesignIds> = None;
    let declared = |bundle: &BundleAsset| {
        [
            bundle
                .new_game_scenario
                .as_ref()
                .map(|_| "new_game_scenario"),
            bundle
                .training_scenario
                .as_ref()
                .map(|_| "training_scenario"),
            bundle.rock_designs.as_ref().map(|_| "rock_designs"),
        ]
        .into_iter()
        .flatten()
    };
    if let Some(catalog) = catalog {
        for entry in &catalog.entries {
            let Some(bundle) = catalog_bundle(entry, &optional).and_then(|h| bundles.get(h)) else {
                continue;
            };
            if entry.decl.base {
                new_game.clone_from(&bundle.new_game_scenario);
                training.clone_from(&bundle.training_scenario);
                rock_ids.clone_from(&bundle.rock_designs);
                continue;
            }
            for field in declared(bundle) {
                warn!(
                    "register_bundles: mod '{}' declares {field}; ignored - only the base \
                     bundle declares it",
                    entry.decl.id
                );
            }
        }
    }
    for m in &downloaded.0 {
        let Some(bundle) = bundles.get(&m.bundle) else {
            continue;
        };
        for field in declared(bundle) {
            warn!(
                "register_bundles: downloaded mod '{}' declares {field}; ignored - only the \
                 base bundle declares it",
                m.record.id
            );
        }
    }
    commands.insert_resource(NewGameStart(new_game));

    let mut content_issues = nova_scenario::prelude::ContentIssues::default();
    // Collect every enabled bundle in topological dependency order and compile
    // their `.nova` files into `GameNovaWorld`. A RON-only bundle is a package
    // too: it carries dependencies and the RON ids a `.nova` override may target.
    let mut nova_packages: Vec<nova_lang::compile::ModPackage> = Vec::new();
    let mut missing_nova_file = false;
    for (mod_id, bundle, items) in &bundle_items {
        let mut files = Vec::with_capacity(bundle.nova_files.len());
        for nova_handle in &bundle.nova_files {
            let Some(nova_asset) = nova_files.get(nova_handle) else {
                let path = nova_handle
                    .path()
                    .map_or_else(|| "<unknown>".to_string(), ToString::to_string);
                let message = format!("mod '{mod_id}' .nova file '{path}' failed to load");
                error!(
                    "register_bundles: {message} (the loader error above says why); \
                     cannot compile GameNovaWorld"
                );
                content_issues
                    .0
                    .entry(NOVA_WORLD_ISSUES_KEY.to_string())
                    .or_default()
                    .push(nova_scenario::prelude::LintIssue {
                        severity: nova_scenario::prelude::LintSeverity::Error,
                        scenario: NOVA_WORLD_ISSUES_KEY.to_string(),
                        message,
                    });
                missing_nova_file = true;
                continue;
            };
            files.push(nova_asset.0.clone());
        }
        let mut dependencies = bundle.meta.dependencies.clone();
        if *mod_id != BASE_MOD_ID && !dependencies.iter().any(|dep| dep == BASE_MOD_ID) {
            dependencies.push(BASE_MOD_ID.to_string());
        }
        nova_packages.push(nova_lang::compile::ModPackage {
            id: (*mod_id).to_string(),
            namespace: namespace_of(mod_id),
            dependencies,
            files,
            external: items
                .iter()
                .filter_map(Content::external_declaration)
                .collect(),
        });
    }
    let has_nova_files = nova_packages
        .iter()
        .any(|package| !package.files.is_empty());
    let mut pricing = Default::default();
    let mut salvage = Default::default();
    let mut cargo_factions = std::collections::BTreeMap::new();
    let mut cargo_consts = Default::default();
    // The effective `.nova` gameplay the catalog digest covers. A world with
    // `.nova` packages that did not compile has no digest, so no save pins it.
    let mut nova_gameplay: Result<Option<nova_lang::gameplay::CompiledGameplay>, String> =
        if missing_nova_file {
            Err("a .nova file failed to load".to_string())
        } else {
            Ok(None)
        };
    let mut nova_sections = Vec::new();
    let packs: Vec<overrides::OverridePack<'_>> = bundle_items
        .iter()
        .map(|(id, bundle, items)| overrides::OverridePack {
            id,
            namespace: namespace_of(id),
            dependencies: &bundle.meta.dependencies,
            ron: items.iter().collect(),
        })
        .collect();
    // The `.nova` asteroids scenario lint checks each `design` against; none
    // when the world did not compile, so every authored design is refused.
    let mut known_asteroids = nova_scenario::prelude::KnownAsteroidDesigns::default();
    if has_nova_files && !missing_nova_file {
        let projected = nova_lang::compile::compile_world(&nova_packages)
            .map_err(|errors| {
                errors
                    .into_iter()
                    .map(|error| error.to_string())
                    .collect::<Vec<_>>()
            })
            .and_then(|compiled| {
                let mut sections = Vec::new();
                let presentations = overrides::presentations(&packs, &nova::dressable(&compiled))
                    .map_err(|faults| {
                    faults
                        .into_iter()
                        .map(|fault| fault.message)
                        .collect::<Vec<_>>()
                })?;
                let projection = nova::project(&compiled, &presentations)
                    .map_err(|error| vec![error.message])?;
                let global_events = projection.global_events;
                let content = projection
                    .content
                    .into_iter()
                    .map(|mut entry| {
                        // Every `.nova` package is a loaded bundle: the
                        // packages are built from `bundle_items` above.
                        let (_, bundle, _) = bundle_items
                            .iter()
                            .find(|(id, _, _)| *id == entry.source.package)
                            .expect("a .nova package is a loaded bundle");
                        let (declared_deps, deps) = &ref_deps[entry.source.package.as_str()];
                        let scope = mod_refs::RefScope {
                            self_base: &bundle.resource_base,
                            self_resources: &bundle.resources,
                            declared_deps,
                            deps,
                        };
                        for message in mod_refs::resource_ref_violations(&entry.content, &scope) {
                            error!("register_bundles: content {message}");
                            undeclared_ref_issues.push((entry.content.id().to_string(), message));
                        }
                        entry.content = mod_refs::rewrite_refs(&entry.content, &scope);
                        if let Content::Section(config) = &entry.content {
                            sections.push(NovaSection {
                                package: entry.source.package.clone(),
                                file: entry.source.file,
                                offset: entry.source.span.offset,
                                config: config.as_ref().clone(),
                            });
                        }
                        entry.content
                    })
                    .collect::<Vec<_>>();
                Ok((compiled, content, sections, global_events))
            });
        match projected {
            Ok((compiled, content, sections, global_events)) => {
                nova_sections = sections;
                pricing = compiled.pricing.clone();
                salvage = compiled.salvage.clone();
                cargo_consts = compiled.cargo_consts.clone();
                cargo_factions = compiled
                    .faction_profiles
                    .values()
                    .map(|profile| {
                        (
                            profile.id.to_string(),
                            profile
                                .roles
                                .iter()
                                .map(|(role, spec)| {
                                    (
                                        role.clone(),
                                        spec.cargo.iter().map(|id| id.as_str().into()).collect(),
                                    )
                                })
                                .collect(),
                        )
                    })
                    .collect();
                // RON holds no gameplay, so no RON item merged earlier shares
                // a kind and id with a `.nova` item.
                for item in &content {
                    merge_content_item(item, &mut outcome);
                }
                nova_gameplay = Ok(Some(compiled.gameplay()));
                known_asteroids =
                    nova_scenario::prelude::KnownAsteroidDesigns::from_world(&compiled);
                commands.insert_resource(GameNovaWorld(compiled));
                commands.insert_resource(GlobalEventHandlers(global_events));
            }
            Err(errors) => {
                nova_gameplay = Err("the .nova world did not compile".to_string());
                for message in errors {
                    error!("register_bundles: .nova world error: {message}");
                    content_issues
                        .0
                        .entry(NOVA_WORLD_ISSUES_KEY.to_string())
                        .or_default()
                        .push(nova_scenario::prelude::LintIssue {
                            severity: nova_scenario::prelude::LintSeverity::Error,
                            scenario: NOVA_WORLD_ISSUES_KEY.to_string(),
                            message,
                        });
                }
                commands.remove_resource::<GameNovaWorld>();
                commands.remove_resource::<GlobalEventHandlers>();
            }
        }
    } else {
        // With no `.nova` file, every RON presentation is an orphan.
        if !missing_nova_file {
            if let Err(faults) =
                overrides::presentations(&packs, &overrides::NovaDressable::default())
            {
                nova_gameplay = Err("a presentation has no .nova declaration".to_string());
                for message in faults.into_iter().map(|fault| fault.message) {
                    error!("register_bundles: .nova world error: {message}");
                    content_issues
                        .0
                        .entry(NOVA_WORLD_ISSUES_KEY.to_string())
                        .or_default()
                        .push(nova_scenario::prelude::LintIssue {
                            severity: nova_scenario::prelude::LintSeverity::Error,
                            scenario: NOVA_WORLD_ISSUES_KEY.to_string(),
                            message,
                        });
                }
            }
        }
        commands.remove_resource::<GameNovaWorld>();
        commands.remove_resource::<GlobalEventHandlers>();
    }

    // The rock defaults resolve against the compiled asteroids, overrides
    // applied. A base manifest that names an undeclared or wrong-kind design
    // is a load error, and no generated world arms without the defaults. A
    // world that did not compile has already refused, so it is not checked.
    let rocks = match (&nova_gameplay, rock_ids) {
        (Ok(_), Some(ids)) => Some(known_asteroids.rock_designs(ids.pairs())),
        _ => None,
    };
    match rocks {
        Some(Ok(rocks)) => commands.insert_resource(rocks),
        Some(Err(faults)) => {
            for message in faults {
                error!("register_bundles: base manifest: {message}");
                content_issues
                    .0
                    .entry(NOVA_WORLD_ISSUES_KEY.to_string())
                    .or_default()
                    .push(nova_scenario::prelude::LintIssue {
                        severity: nova_scenario::prelude::LintSeverity::Error,
                        scenario: NOVA_WORLD_ISSUES_KEY.to_string(),
                        message,
                    });
            }
            commands.remove_resource::<RockDesigns>();
        }
        None => commands.remove_resource::<RockDesigns>(),
    }

    // No packs rather than empty packs: an open world arms only over a catalog
    // that really loaded, and refuses to arm without one.
    let loaded = match (catalog, nova_gameplay) {
        (Some(_), Ok(nova)) => loaded_section_packs(&bundle_items, nova.as_ref(), nova_sections),
        (None, _) => Err("the mods catalog was not loaded".to_string()),
        (Some(_), Err(fault)) => Err(fault),
    };
    match loaded {
        Ok(loaded) => commands.insert_resource(loaded),
        Err(fault) => {
            error!(
                "register_bundles: no loaded section packs, so an open world refuses to arm: \
                 {fault}"
            );
            commands.remove_resource::<LoadedSectionPacks>();
        }
    }

    // The runtime content gate: lint every registered scenario against the
    // MERGED registries - the only place cross-mod references are decidable.
    // `on_load_scenario` refuses Error-flagged scenarios; the menu filters them
    // out of the backdrop draw.
    let merged_sections =
        nova_scenario::prelude::KnownSections::from_configs(outcome.sections.iter());
    let merged_ships = nova_scenario::prelude::KnownShipDesigns::from_configs(outcome.ships.iter());
    let merged_research = GameResearchTree::new(outcome.research_nodes.clone());
    let merged_stations = nova_scenario::prelude::KnownStationDesigns::from_configs(
        outcome.stations.iter(),
        &merged_research,
    );
    let merged_scenarios: std::collections::HashSet<String> =
        outcome.scenarios.keys().cloned().collect();
    // Every merged scenario by id, so campaign lint can refuse a member that
    // is scenery, a lesson's range or a session-seeded world rather than a
    // launchable chapter - and so lesson lint can check the other direction.
    let merged_by_id: HashMap<String, &ScenarioConfig> = outcome
        .scenarios
        .values()
        .map(|scenario| (scenario.id.clone(), scenario))
        .collect();
    let merged_practice_ranges: std::collections::HashSet<String> = merged_by_id
        .iter()
        .filter(|(_, scenario)| scenario.role.is_lesson())
        .map(|(id, _)| id.clone())
        .collect();
    // Everything a player can be sent into, which is what may PROVE a lesson:
    // a chapter or a range, never scenery.
    let merged_launchable: std::collections::HashSet<String> = merged_by_id
        .iter()
        .filter(|(_, scenario)| !scenario.role.is_backdrop())
        .map(|(id, _)| id.clone())
        .collect();
    // Basic Training launches with no world setup: its start must be a
    // registered scenario a player flies, with a world of its own. Anything
    // else is a load error and the menu offers no Basic Training start.
    let training_fault = training
        .as_ref()
        .and_then(|start| match merged_by_id.get(start) {
            None => Some(format!(
                "base declares training_scenario '{start}', which no bundle provides"
            )),
            Some(scenario) if scenario.role.is_backdrop() => Some(format!(
                "base declares training_scenario '{start}', which is a backdrop"
            )),
            Some(scenario) if scenario.world.needs_session() => Some(format!(
                "base declares training_scenario '{start}', whose world takes its seed from New \
             Game"
            )),
            Some(_) => None,
        });
    if let Some(message) = training_fault {
        error!("register_bundles: base manifest: {message}");
        content_issues
            .0
            .entry(NOVA_WORLD_ISSUES_KEY.to_string())
            .or_default()
            .push(nova_scenario::prelude::LintIssue {
                severity: nova_scenario::prelude::LintSeverity::Error,
                scenario: NOVA_WORLD_ISSUES_KEY.to_string(),
                message,
            });
        training = None;
    }
    commands.insert_resource(TrainingStart(training));
    let merged_items = GameItems::new(outcome.items);
    // The same compiled catalog the game runs with: a style dropped here for
    // bad greebles must show up as an unknown-style content issue below, not
    // just panic later at `ShipStyle::resolve`.
    let merged_styles = compiled_catalog(outcome.styles, outcome.palettes);
    // Every MERGED ship, checked where it is authored: a scenario referencing
    // one only checks that the id resolves, so this is the pass that sees the
    // hull's own geometry. Findings key on the ship id in the shared channel.
    for ship in &outcome.ships {
        let found = nova_scenario::prelude::lint_ship_design_config(
            ship,
            &merged_sections,
            &merged_items,
            ship.id.as_str(),
        );
        for issue in &found {
            warn!(
                "register_bundles: content lint [{:?}] ship '{}': {}",
                issue.severity, issue.scenario, issue.message
            );
        }
        if !found.is_empty() {
            content_issues
                .0
                .entry(ship.id.to_string())
                .or_default()
                .extend(found);
        }
    }
    // Every MERGED section prototype's build recipe, checked against the
    // merged item catalog: a recipe names parts, so only the effective catalog
    // can say whether it is buildable. Its full expansion is planned with the
    // merged recipes at every merged station's research and each tier band.
    // Findings key on the section id.
    let merged_recipes = GameRecipes::new(outcome.recipes.clone());
    let craft_sites = nova_scenario::prelude::section_craft_sites(
        &merged_research,
        outcome.stations.iter().map(|station| &station.design),
    );
    for section in merged_sections.catalog().0.iter() {
        let id = section.base.id.as_str();
        let mut found = nova_scenario::prelude::lint_section_recipe(
            section,
            merged_recipes.section_recipe(id),
            &merged_items,
            salvage.default_strip_yield as f32,
            id,
        );
        found.extend(nova_scenario::prelude::lint_section_requirements(
            section,
            &merged_recipes,
            &craft_sites,
            id,
        ));
        for issue in &found {
            warn!(
                "register_bundles: content lint [{:?}] section '{}': {}",
                issue.severity, issue.scenario, issue.message
            );
        }
        if !found.is_empty() {
            content_issues
                .0
                .entry(id.to_string())
                .or_default()
                .extend(found);
        }
    }
    // Every MERGED station, checked where it is authored, like the ships.
    for station in &outcome.stations {
        let found = nova_scenario::prelude::lint_station_design(
            station.id.as_str(),
            &station.design,
            &merged_sections,
            &merged_items,
            &merged_research,
            station.id.as_str(),
        );
        for issue in &found {
            warn!(
                "register_bundles: content lint [{:?}] station '{}': {}",
                issue.severity, issue.scenario, issue.message
            );
        }
        if !found.is_empty() {
            content_issues
                .0
                .entry(station.id.to_string())
                .or_default()
                .extend(found);
        }
    }
    outcome.job_designs.retain(|id, design| {
        let faults = design.faults(&merged_items);
        if faults.is_empty() {
            return true;
        }
        let key = id.to_string();
        let issues = content_issues.0.entry(key.clone()).or_default();
        for fault in faults {
            warn!("register_bundles: content lint [Error] {fault}");
            issues.push(nova_scenario::prelude::LintIssue::error(&key, fault));
        }
        false
    });
    // Every MERGED start role, checked against the merged ships: a role may
    // name a hull another mod ships.
    for role in &outcome.start_roles {
        let found = nova_scenario::prelude::lint_start_role(
            role,
            &merged_ships,
            &merged_sections,
            &merged_items,
            &merged_styles,
            &merged_research,
            role.id.as_str(),
            |id| outcome.job_designs.contains_key(id),
        );
        for issue in &found {
            warn!(
                "register_bundles: content lint [{:?}] start role '{}': {}",
                issue.severity, issue.scenario, issue.message
            );
        }
        if !found.is_empty() {
            content_issues
                .0
                .entry(role.id.to_string())
                .or_default()
                .extend(found);
        }
    }
    outcome.start_roles.retain(|role| {
        !role.goal.steps.is_empty()
            && role
                .goal
                .steps
                .iter()
                .all(|step| step.count > 0 && outcome.job_designs.contains_key(&step.job))
    });
    // Check merged cargo against merged items, including cross-mod items.
    outcome.cargo_tables.retain(|table| {
        let found: Vec<nova_scenario::prelude::LintIssue> =
            crate::items::cargo_faults(table, &merged_items)
                .into_iter()
                .map(|message| nova_scenario::prelude::LintIssue {
                    severity: nova_scenario::prelude::LintSeverity::Error,
                    scenario: table.id.to_string(),
                    message,
                })
                .collect();
        for issue in &found {
            warn!(
                "register_bundles: content lint [{:?}] cargo '{}': {}",
                issue.severity, issue.scenario, issue.message
            );
        }
        let valid = found.is_empty();
        if !valid {
            content_issues
                .0
                .entry(table.id.to_string())
                .or_default()
                .extend(found);
        }
        valid
    });
    let merged_cargo = GameCargoTables {
        tables: outcome
            .cargo_tables
            .iter()
            .cloned()
            .map(|table| (table.id.clone(), table))
            .collect(),
        factions: cargo_factions,
        constants: GameCargoConsts(cargo_consts.clone()),
    };
    for scenario in outcome.scenarios.values() {
        let found = nova_scenario::prelude::lint_scenario(
            scenario,
            &merged_sections,
            &merged_ships,
            &merged_stations,
            &merged_scenarios,
            &merged_items,
            &merged_styles,
            &known_asteroids,
        );
        for issue in &found {
            warn!(
                "register_bundles: content lint [{:?}] scenario '{}': {}",
                issue.severity, issue.scenario, issue.message
            );
        }
        if !found.is_empty() {
            content_issues.0.insert(scenario.id.clone(), found);
        }
    }
    // Campaign membership: every member id a campaign lists must resolve to a
    // merged scenario, or the picker renders a header row that launches nothing.
    // Findings are keyed by the campaign id in the shared ContentIssues channel.
    for campaign in outcome.campaigns.values() {
        let found = nova_scenario::prelude::lint_campaign(campaign, &merged_by_id);
        for issue in &found {
            warn!(
                "register_bundles: content lint [{:?}] campaign '{}': {}",
                issue.severity, issue.scenario, issue.message
            );
        }
        if !found.is_empty() {
            content_issues
                .0
                .entry(campaign.id.clone())
                .or_default()
                .extend(found);
        }
    }
    // Lesson references: a Practice button may only hand off to a scenario
    // that declares itself a practice range, and this is the only place that is
    // decidable across mods - a mod's lesson may practise in a base range, and
    // `content lint` never sees an installed mod. Findings are keyed by the
    // LESSON id in the same channel, so the handbook can refuse to offer one.
    let lesson_findings = nova_training::prelude::lint_lessons(
        outcome.lessons.iter(),
        &merged_scenarios,
        &merged_practice_ranges,
        &merged_launchable,
    )
    .into_iter()
    .chain(nova_training::prelude::unused_practice_ranges(
        outcome.lessons.iter(),
        &merged_practice_ranges,
    ));
    for issue in lesson_findings {
        warn!(
            "register_bundles: content lint [{:?}] lesson '{}': {}",
            issue.severity, issue.lesson, issue.message
        );
        content_issues
            .0
            .entry(issue.lesson.clone())
            .or_default()
            .push(nova_scenario::prelude::LintIssue {
                severity: match issue.severity {
                    LessonSeverity::Error => nova_scenario::prelude::LintSeverity::Error,
                    LessonSeverity::Warn => nova_scenario::prelude::LintSeverity::Warn,
                },
                scenario: issue.lesson,
                message: issue.message,
            });
    }

    // Fold in the resource-ref findings gathered while flattening (undeclared
    // `self://` and ungated `dep://<id>/` refs): an Error per (content id,
    // message) so the gate refuses that item.
    for (content_id, message) in undeclared_ref_issues {
        content_issues
            .0
            .entry(content_id.clone())
            .or_default()
            .push(nova_scenario::prelude::LintIssue {
                severity: nova_scenario::prelude::LintSeverity::Error,
                scenario: content_id,
                message,
            });
    }

    commands.insert_resource(GameSections(outcome.sections));
    publish_scenarios(&mut commands, outcome.scenarios);
    commands.insert_resource(outcome.campaigns);
    commands.insert_resource(merged_styles);
    commands.insert_resource(GameShipDesigns(outcome.ships));
    commands.insert_resource(GameStationDesigns(outcome.stations));
    commands.insert_resource(GameStartRoles(outcome.start_roles));
    commands.insert_resource(GameJobDesigns(outcome.job_designs));
    let mut valid_repairs = true;
    for rule in outcome.hull_repairs.0.values() {
        let faults = crate::items::hull_repair_faults(rule, &merged_items);
        for message in faults {
            valid_repairs = false;
            error!("register_bundles: {message}");
            content_issues
                .0
                .entry("hull repairs".into())
                .or_default()
                .push(nova_scenario::prelude::LintIssue {
                    severity: nova_scenario::prelude::LintSeverity::Error,
                    scenario: "hull repairs".into(),
                    message,
                });
        }
    }
    commands.insert_resource(content_issues);
    if valid_repairs && !outcome.hull_repairs.0.is_empty() {
        commands.insert_resource(outcome.hull_repairs);
    } else {
        commands.remove_resource::<GameHullRepairs>();
    }
    commands.insert_resource(merged_cargo);
    commands.insert_resource(GameRecipes::new(outcome.recipes));
    commands.insert_resource(GameConsumables::new(outcome.consumables));
    commands.insert_resource(merged_research);
    commands.insert_resource(GameEncounters::new(outcome.encounters));
    commands.insert_resource(GameMusicTracks::new(outcome.music_tracks));
    commands.insert_resource(GamePricingConsts(pricing));
    commands.insert_resource(GameSalvageConsts(salvage));
    commands.insert_resource(GameCargoConsts(cargo_consts));
    commands.insert_resource(TrainingCatalog::new(outcome.lessons));
    commands.insert_resource(GameUiThemes(outcome.ui_themes));
    commands.insert_resource(merged_items);
}

fn nova_item_design(decl: &nova_lang::ast::ItemDecl, price_cr: Option<u64>) -> ItemDesign {
    ItemDesign {
        id: ItemDesignId::from(decl.id.as_str()),
        name: decl.name.clone(),
        about: decl.description.clone(),
        category: item_category(decl.category),
        mass_g: decl.mass_g.min(u64::from(u32::MAX)) as u32,
        target_price_cr: price_cr.map(|cr| cr.min(u64::from(u32::MAX)) as u32),
        craft_only: decl.craft_only,
    }
}

/// The runtime category of a `.nova` item category.
pub(crate) fn item_category(category: nova_lang::ast::ItemCategoryType) -> ItemCategoryType {
    use nova_lang::ast::ItemCategoryType as Nova;
    match category {
        Nova::Raw => ItemCategoryType::Raw,
        Nova::Material => ItemCategoryType::Material,
        Nova::Repair => ItemCategoryType::Repair,
        Nova::Ammo => ItemCategoryType::Ammo,
        Nova::Medical => ItemCategoryType::Medical,
        Nova::Food => ItemCategoryType::Food,
        Nova::Parts => ItemCategoryType::Parts,
        Nova::Contraband => ItemCategoryType::Contraband,
    }
}

fn repair_consumable(handler: &nova_lang::ast::EventHandler) -> Option<ConsumableDesign> {
    use nova_lang::ast::CallArgValue;

    if handler.event != "OnItemUsed" {
        return None;
    }
    let named = |arg: &nova_lang::ast::CallArg, name| arg.name.as_deref() == Some(name);
    let item = handler
        .filters
        .iter()
        .filter(|filter| filter.name == "item")
        .find_map(|filter| {
            filter.args.iter().find_map(|arg| match &arg.value {
                CallArgValue::SlashId(id) if named(arg, "id") => Some(id),
                _ => None,
            })
        })?;
    let action = handler
        .actions
        .iter()
        .find(|action| action.name == "repair_section")?;
    let get = |name| {
        action
            .args
            .iter()
            .find(|arg| named(arg, name))
            .map(|arg| &arg.value)
    };
    let positive = |value: f64| {
        let value = value as f32;
        (value.is_finite() && value > 0.0).then_some(value)
    };
    let health = match get("health").or_else(|| get("amount"))? {
        CallArgValue::Int(value) => positive(*value as f64)?,
        CallArgValue::Float(value) => positive(*value)?,
        _ => return None,
    };
    let duration_secs = match get("duration") {
        None => 1.0,
        Some(CallArgValue::DurationSecs(value)) => positive(*value)?,
        _ => return None,
    };
    Some(ConsumableDesign {
        item: item.as_str().into(),
        effect: ConsumableType::Repair {
            health,
            duration_secs,
        },
    })
}

/// Every error [`lint_section_config`](nova_scenario::prelude::lint_section_config)
/// finds in one bundle's sections, plus every
/// [`section_id_errors`](nova_scenario::prelude::section_id_errors) and every
/// inline [`lint_strip_keep`](nova_scenario::prelude::lint_strip_keep) finds
/// in one bundle's ship designs and station hulls, charged to `mod_id`.
/// Warnings are logged here and do not refuse the bundle.
///
/// A content file that did not load is skipped: the flatten reports it.
fn section_errors(
    mod_id: &str,
    bundle: &BundleAsset,
    contents: &Assets<ContentAsset>,
) -> Vec<nova_scenario::prelude::LintIssue> {
    let mut errors = Vec::new();
    let items = bundle
        .content
        .iter()
        .filter_map(|handle| contents.get(handle))
        .flat_map(|content| content.0.iter());
    for item in items {
        let (owner, design) = match item {
            Content::Section(config) => {
                for issue in nova_scenario::prelude::lint_section_config(config, mod_id) {
                    match issue.severity {
                        nova_scenario::prelude::LintSeverity::Error => errors.push(issue),
                        nova_scenario::prelude::LintSeverity::Warn => {
                            warn!(
                                "register_bundles: content lint [Warn] mod '{mod_id}': {}",
                                issue.message
                            );
                        }
                    }
                }
                continue;
            }
            Content::Ship(prototype) => (format!("ship '{}'", prototype.id), &prototype.design),
            Content::Station(design) => (format!("station '{}'", design.id), &design.design.hull),
            _ => continue,
        };
        let ids = nova_scenario::prelude::section_id_errors(design)
            .into_iter()
            .map(|error| error.to_string());
        let kept = design
            .sections
            .iter()
            .filter_map(|section| match &section.source {
                SectionSource::Inline(inline) => {
                    nova_scenario::prelude::lint_strip_keep(inline, None, mod_id)
                }
                SectionSource::Prototype { .. } => None,
            })
            .map(|issue| issue.message);
        errors.extend(
            ids.chain(kept)
                .map(|message| nova_scenario::prelude::LintIssue {
                    severity: nova_scenario::prelude::LintSeverity::Error,
                    scenario: mod_id.to_string(),
                    message: format!("{owner}: {message}"),
                }),
        );
    }
    errors
}

/// The version of the canonical form [`ContentCatalogDigest`] hashes. Change
/// it with any change to what the digest covers or how it is written, so an
/// old pin cannot match a new form.
const CONTENT_CATALOG_DIGEST_VERSION: u32 = 4;

/// One merged bundle: its mod id, its asset and its rewritten content items,
/// in merge order.
type LoadedBundle<'a> = (&'a str, &'a BundleAsset, Vec<Content>);

/// The identity of the whole effective loaded catalog: every merged RON
/// content item with the mod it came from, every merged mod's metadata, and
/// the effective linked `.nova` gameplay ([`CompiledGameplay`]).
///
/// Independent of merge, item and map order; changed by any change to an
/// effective item, the mod whose definition won, a mod's metadata, or an
/// effective `.nova` gameplay value, or the mod a `.nova` section is credited
/// to. Not changed by `.nova` formatting, comments, item or research
/// descriptions, or which mod wrote any other `.nova` declaration. Raw resource bytes, such as a GLB a section names, are not
/// covered.
///
/// [`CompiledGameplay`]: nova_lang::gameplay::CompiledGameplay
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContentCatalogDigest(pub u64);

/// One merged bundle's section prototypes, labeled by the mod that loaded
/// them.
#[derive(Clone, Debug)]
pub struct LoadedSectionPack {
    /// The mod id.
    pub id: String,
    /// The mods this one overlays: its declared dependencies and, for every
    /// mod but the base game, the base game. Sorted, without repeats.
    pub dependencies: Vec<String>,
    /// The sections the mod defines: its RON sections, refs rewritten, in
    /// authored order, then the `.nova` sections the linker credits to it, by
    /// file in manifest order and then by position in the file. A repeated
    /// RON id stays, so a consumer can refuse it. A `.nova` section is the
    /// effective `.nova` declaration of its id; a RON section of a dependency
    /// may share the id, and the dependency order makes the `.nova` one win.
    pub sections: Vec<SectionConfig>,
}

/// The section packs the last merge registered and the digest of the
/// catalog they came from.
///
/// Inserted by [`register_bundles`] with the other registries. Absent when
/// the catalog did not load or has no canonical form, or when the `.nova`
/// world did not load or compile; the merge logs why.
#[derive(Resource, Clone, Debug)]
pub struct LoadedSectionPacks {
    /// Every merged bundle, in merge order.
    pub packs: Vec<LoadedSectionPack>,
    /// The digest of the whole effective catalog, not only its sections.
    pub digest: ContentCatalogDigest,
}

/// One effective `.nova` section and the declaration that won its id.
struct NovaSection {
    /// The mod the linker credits with the section.
    package: String,
    /// The declaring file's index in that mod's manifest.
    file: usize,
    /// The declaration's byte offset in that file.
    offset: usize,
    /// The projected section.
    config: SectionConfig,
}

/// The section packs of `bundles` and `nova_sections` and the digest of
/// `bundles` and `nova`.
fn loaded_section_packs(
    bundles: &[LoadedBundle<'_>],
    nova: Option<&nova_lang::gameplay::CompiledGameplay>,
    mut nova_sections: Vec<NovaSection>,
) -> Result<LoadedSectionPacks, String> {
    let credits: BTreeMap<&str, &str> = nova_sections
        .iter()
        .map(|section| (section.config.base.id.as_str(), section.package.as_str()))
        .collect();
    let digest = content_catalog_digest(bundles, nova, &credits)?;
    nova_sections
        .sort_by(|a, b| (&a.package, a.file, a.offset).cmp(&(&b.package, b.file, b.offset)));
    let mut packs: Vec<LoadedSectionPack> = bundles
        .iter()
        .map(|(id, bundle, items)| {
            let mut dependencies: BTreeSet<String> =
                bundle.meta.dependencies.iter().cloned().collect();
            if *id != BASE_MOD_ID {
                dependencies.insert(BASE_MOD_ID.to_string());
            }
            LoadedSectionPack {
                id: (*id).to_string(),
                dependencies: dependencies.into_iter().collect(),
                sections: items
                    .iter()
                    .filter_map(|item| match item {
                        Content::Section(config) => Some(config.as_ref().clone()),
                        _ => None,
                    })
                    .collect(),
            }
        })
        .collect();
    for section in nova_sections {
        let pack = packs
            .iter_mut()
            .find(|pack| pack.id == section.package)
            .ok_or_else(|| {
                format!(
                    ".nova section '{}' belongs to mod '{}', which is not a merged bundle",
                    section.config.base.id, section.package
                )
            })?;
        pack.sections.push(section.config);
    }
    Ok(LoadedSectionPacks { packs, digest })
}

/// FNV-1a 64 over the version, then every bundle's metadata in mod id order,
/// then every effective item in kind and id order with the mod whose
/// definition won, then the `.nova` gameplay or its absence, then the mod
/// each `.nova` section is credited to, each in its canonical form.
///
/// The effective item follows [`merge_bundles`]: the last bundle wins an id,
/// and within one bundle the first copy does. The `.nova` linker already kept
/// only effective declarations, so `nova` carries no source mod. Only a
/// section's credit is gameplay: generated ships prefer parts from one pack.
fn content_catalog_digest(
    bundles: &[LoadedBundle<'_>],
    nova: Option<&nova_lang::gameplay::CompiledGameplay>,
    nova_section_credits: &BTreeMap<&str, &str>,
) -> Result<ContentCatalogDigest, String> {
    let mut effective: BTreeMap<(&str, &str), (&str, &Content)> = BTreeMap::new();
    for (source, _, items) in bundles {
        let mut seen = HashSet::new();
        for item in items {
            if seen.insert((item.kind(), item.id())) {
                effective.insert((item.kind(), item.id()), (source, item));
            }
        }
    }
    let mut packs: Vec<&LoadedBundle<'_>> = bundles.iter().collect();
    packs.sort_by_key(|(id, _, _)| *id);

    let mut bytes = CONTENT_CATALOG_DIGEST_VERSION.to_le_bytes().to_vec();
    bytes.extend((packs.len() as u64).to_le_bytes());
    for (id, bundle, _) in packs {
        let mut meta = bundle.meta.clone();
        meta.dependencies.sort();
        let mut resources: Vec<&str> = bundle.resources.iter().map(String::as_str).collect();
        resources.sort_unstable();
        let metadata = (
            id,
            &meta,
            &bundle.new_game_scenario,
            &bundle.resource_base,
            &resources,
        );
        canonical::write_canonical(&metadata, &mut bytes)
            .map_err(|fault| format!("mod '{id}' metadata: {fault}"))?;
    }
    for ((kind, id), (source, item)) in effective {
        canonical::write_canonical(&(source, item), &mut bytes)
            .map_err(|fault| format!("{kind} '{id}' from mod '{source}': {fault}"))?;
    }
    canonical::write_canonical(&(nova, nova_section_credits), &mut bytes)
        .map_err(|fault| format!(".nova gameplay: {fault}"))?;
    Ok(ContentCatalogDigest(Fnv64::new().write(&bytes).finish()))
}

/// The scenario ids the last merge published, so the next one knows which
/// entries of [`GameScenarios`] are ITS to replace.
#[derive(Resource, Default)]
pub(crate) struct ContentScenarioIds(HashSet<String>);

/// Replace what CONTENT declares in [`GameScenarios`] and keep the rest.
///
/// Scenarios are the one merged registry code also writes into: the editor's
/// sandbox and a probe fixture have no content file behind them, and a re-merge
/// that rebuilt the whole resource deleted them - which a live re-merge does
/// whenever an enabled mod's bundle lands after the first pass. What a previous
/// merge published is dropped (a removed mod's chapters really do go), and
/// everything else survives.
fn publish_scenarios(commands: &mut Commands, published: GameScenarios) {
    commands.queue(move |world: &mut World| {
        let mine = world
            .remove_resource::<ContentScenarioIds>()
            .unwrap_or_default();
        let mut registry = world.remove_resource::<GameScenarios>().unwrap_or_default();
        registry.0.retain(|id, _| !mine.0.contains(id));
        world.insert_resource(ContentScenarioIds(published.0.keys().cloned().collect()));
        registry.0.extend(published.0);
        world.insert_resource(registry);
    });
}

/// The result of merging an ordered list of bundles: the id-keyed registries plus
/// any intra-bundle id conflicts that were detected (and skipped).
#[derive(Default)]
pub struct MergeOutcome {
    /// Sections in registration order (base then mods), overlaid last-wins by id.
    pub sections: Vec<SectionConfig>,
    /// Scenarios keyed by id, overlaid last-wins.
    pub scenarios: GameScenarios,
    /// Campaigns keyed by id, overlaid last-wins (a later bundle may replace an
    /// earlier campaign's membership by declaring the same id).
    pub campaigns: GameCampaigns,
    /// Skin styles in registration order, overlaid last-wins by id - so a mod
    /// restyles a base look by declaring the same id.
    pub styles: Vec<ShipStyleConfig>,
    /// Faction palettes in registration order, overlaid last-wins by id - so a
    /// mod recolours a base civilization's palette by declaring the same id.
    pub palettes: Vec<FactionPaletteConfig>,
    /// Ships in registration order, overlaid last-wins by id - so a mod
    /// rebuilds a base hull by declaring the same id.
    pub ships: Vec<ShipDesignPrototype>,
    /// Handbook lessons in registration order, overlaid last-wins by id - so a
    /// mod re-teaches a base lesson by declaring its id, and adds one to a
    /// category by declaring a new one. The registration order is NOT the draw
    /// order: `TrainingCatalog::new` sorts by category, authored order and id,
    /// so which mod arrived first never decides how the handbook reads.
    pub lessons: Vec<Lesson>,
    /// UI themes in registration order, overlaid last-wins by id - so a mod
    /// restyles a shipped look by declaring its id and adds one by declaring a
    /// new id. The order is what the Settings picker lists, so the base mod's
    /// default stays first.
    pub ui_themes: Vec<UiThemeConfig>,
    /// Items in registration order, overlaid last-wins by id. The gate in
    /// [`register_bundles`] has already refused every pack that may not
    /// replace an item it shares, so the winner is the dependent pack.
    pub items: Vec<ItemDesign>,
    /// Stations in registration order, overlaid last-wins by id - so a mod
    /// rebuilds a base station by declaring the same id.
    pub stations: Vec<StationDesignPrototype>,
    /// Start roles in registration order, overlaid last-wins by id - so a mod
    /// replaces a base role by declaring the same id. The order is what a
    /// role picker lists.
    pub start_roles: Vec<StartRole>,
    /// Authored board and milestone jobs by ID.
    pub job_designs: std::collections::BTreeMap<nova_gameplay::prelude::JobDesignId, JobDesign>,
    /// Cargo tables in registration order, overlaid last-wins by ID.
    pub cargo_tables: Vec<CargoDesign>,
    /// Authored repair rules, overlaid by pattern.
    pub hull_repairs: GameHullRepairs,
    /// Recipes in registration order, overlaid last-wins by id - so a mod
    /// replaces a base recipe by declaring the same id.
    pub recipes: Vec<RecipeDesign>,
    /// Consumables in registration order, overlaid last-wins by item - so a
    /// mod replaces a base consumable by declaring the same item.
    pub consumables: Vec<ConsumableDesign>,
    /// Research nodes in registration order, overlaid last-wins by id in
    /// the place of the node replaced - so a mod replaces a base node by
    /// declaring the same id, and the tree keeps its row order.
    pub research_nodes: Vec<ResearchNodeDesign>,
    /// Encounters in registration order, overlaid last-wins by id - so a mod
    /// replaces a base encounter by declaring the same id.
    pub encounters: Vec<EncounterDesign>,
    /// Music tracks in registration order, overlaid last-wins by id - so a
    /// mod replaces a base track by declaring the same id.
    pub music_tracks: Vec<MusicTrackDesign>,
    /// Human-readable messages, one per intra-bundle duplicate id that was
    /// skipped. Empty on clean data.
    pub conflicts: Vec<String>,
}

/// Merge an ORDERED list of bundles into the id-keyed registries. Each bundle is
/// an ordered list of its `&Content` items (already flattened across the bundle's
/// content files).
///
/// Two overlay rules, mirroring Wesnoth's base+addons model:
/// - CROSS-bundle (a later bundle vs an earlier one): last-wins overlay by id -
///   a mod's `Content` with the same id as the base REPLACES it. This is the
///   whole point of mods.
/// - INTRA-bundle (the same id twice in ONE bundle - including the BASE bundle,
///   whose content files flatten into one bundle): a conflict. The first item is
///   kept, the duplicate is skipped, and a message is recorded. This is an
///   authoring error in any pack, surfaced loudly (the caller logs it) rather than
///   silently last-wins-overlaid like the cross-bundle case - but NOT a panic, so
///   bad mod (or base) data cannot crash the app.
pub fn merge_bundles<'a, B, I>(bundles: B) -> MergeOutcome
where
    B: IntoIterator<Item = I>,
    I: IntoIterator<Item = &'a Content>,
{
    let mut outcome = MergeOutcome::default();

    for bundle in bundles {
        // Ids seen in THIS bundle, per kind - reset each bundle so a later
        // bundle may overlay an earlier one, while a repeat within one bundle
        // conflicts. Keyed by `Content::kind` rather than one set per kind: the
        // seven near-identical blocks this replaces all did the same thing, and
        // an eighth content kind meant writing the block again.
        let mut seen: HashMap<&'static str, HashSet<&str>> = HashMap::new();

        for item in bundle {
            if !seen.entry(item.kind()).or_default().insert(item.id()) {
                outcome.conflicts.push(format!(
                    "{} id '{}' appears more than once in one bundle; \
                     keeping the first, skipping the duplicate",
                    item.kind(),
                    item.id()
                ));
                continue;
            }
            merge_content_item(item, &mut outcome);
        }
    }

    outcome
}

/// The merged styles whose greeble rules compile. A style that does not is
/// logged with every fault and dropped, so the greeble solve never runs it.
/// Content lint refuses the same faults first; a ship that names a dropped
/// style panics at `ShipStyle::resolve`.
fn compiled_styles(styles: Vec<ShipStyleConfig>) -> Vec<ShipStyleConfig> {
    styles
        .into_iter()
        .filter(|style| match style.compile_greebles() {
            Ok(_) => true,
            Err(faults) => {
                for fault in faults {
                    error!("register_bundles: style '{}': {fault}", style.id);
                }
                false
            }
        })
        .collect()
}

/// The compiled style catalog with every merged palette that dresses it
/// cleanly. A palette with a fault is logged and dropped, as a style is; a
/// generated world refuses a catalog left with too few, and a ship that names
/// a dropped palette panics at `ShipStyle::resolve`.
fn compiled_catalog(
    styles: Vec<ShipStyleConfig>,
    palettes: Vec<FactionPaletteConfig>,
) -> GameStyles {
    let styles = GameStyles::new(compiled_styles(styles), Vec::new());
    let palettes = palettes
        .into_iter()
        .filter(|palette| {
            let faults = palette.faults();
            for fault in &faults {
                error!("register_bundles: palette '{}': {fault}", palette.id);
            }
            faults.is_empty()
        })
        .collect();
    GameStyles::new(styles.styles, palettes)
}

/// Route one content item into the accumulating registries with last-wins
/// overlay by id. All kinds overlay identically: a later item (from a later
/// bundle) with the same id replaces the earlier one rather than appending a
/// shadowed duplicate. Sections keep a Vec (order matters for the editor palette)
/// so overlay is a linear replace-in-place; scenarios and campaigns are maps so
/// overlay is a plain `insert`. Called by [`merge_bundles`] once per accepted
/// item.
fn merge_content_item(item: &Content, into: &mut MergeOutcome) {
    match item {
        // Read by the `.nova` projection, which composes it into its section.
        Content::SectionPresentation(_)
        | Content::AsteroidPresentation(_)
        | Content::ShipPresentation(_) => {}
        Content::Section(cfg) => {
            match into.sections.iter_mut().find(|s| s.base.id == cfg.base.id) {
                Some(existing) => *existing = cfg.as_ref().clone(),
                None => into.sections.push(cfg.as_ref().clone()),
            }
        }
        Content::Scenario(cfg) => {
            into.scenarios.insert(cfg.id.clone(), cfg.clone());
        }
        Content::Campaign(cfg) => {
            into.campaigns.insert(cfg.id.clone(), cfg.clone());
        }
        // A Vec like the sections, for the same reason: a style catalog has an
        // order, and overlaying in place keeps a mod's restyle where the base
        // one stood.
        Content::Style(cfg) => match into.styles.iter_mut().find(|s| s.id == cfg.id) {
            Some(existing) => *existing = cfg.clone(),
            None => into.styles.push(cfg.clone()),
        },
        Content::Palette(cfg) => match into.palettes.iter_mut().find(|p| p.id == cfg.id) {
            Some(existing) => *existing = cfg.clone(),
            None => into.palettes.push(cfg.clone()),
        },
        // A Vec for the same reason again: the ship catalog has an order a
        // picker reads, and overlaying in place keeps a mod's rebuild where the
        // base hull stood.
        Content::Ship(cfg) => match into.ships.iter_mut().find(|s| s.id == cfg.id) {
            Some(existing) => *existing = cfg.clone(),
            None => into.ships.push(cfg.clone()),
        },
        // A Vec, overlaid in place, like the rest - though the handbook's own
        // order comes from the lessons' `category`/`order` rather than from
        // this Vec, so an overlay here is about REPLACING a lesson, never
        // about where it draws.
        Content::Lesson(lesson) => match into.lessons.iter_mut().find(|l| l.id == lesson.id) {
            Some(existing) => *existing = lesson.clone(),
            None => into.lessons.push(lesson.clone()),
        },
        // A Vec, overlaid in place, because this order IS the Settings picker's
        // order: a mod that restyles `base/phosphor` must leave the default
        // where the player expects to find it.
        Content::UiTheme(cfg) => match into.ui_themes.iter_mut().find(|t| t.id == cfg.id) {
            Some(existing) => *existing = cfg.as_ref().clone(),
            None => into.ui_themes.push(cfg.as_ref().clone()),
        },
        Content::Item(design) => match into.items.iter_mut().find(|i| i.id == design.id) {
            Some(existing) => *existing = design.clone(),
            None => into.items.push(design.clone()),
        },
        // A Vec, overlaid in place, like the ships it is spawned beside.
        Content::Station(design) => match into.stations.iter_mut().find(|s| s.id == design.id) {
            Some(existing) => *existing = design.clone(),
            None => into.stations.push(design.clone()),
        },
        // A Vec, overlaid in place, so a mod's replacement keeps the base
        // role's place in the picker.
        Content::Job(job) => {
            into.job_designs.insert(job.id.clone(), job.clone());
        }
        Content::StartRole(role) => match into.start_roles.iter_mut().find(|r| r.id == role.id) {
            Some(existing) => *existing = role.clone(),
            None => into.start_roles.push(role.clone()),
        },
        Content::HullRepair(rule) => {
            into.hull_repairs
                .0
                .insert(rule.target.clone(), rule.clone());
        }
        Content::Cargo(profile) => {
            match into.cargo_tables.iter_mut().find(|p| p.id == profile.id) {
                Some(existing) => *existing = profile.clone(),
                None => into.cargo_tables.push(profile.clone()),
            }
        }
        Content::Recipe(recipe) => match into.recipes.iter_mut().find(|r| r.id == recipe.id) {
            Some(existing) => *existing = recipe.clone(),
            None => into.recipes.push(recipe.clone()),
        },
        Content::Consumable(consumable) => {
            match into
                .consumables
                .iter_mut()
                .find(|c| c.item == consumable.item)
            {
                Some(existing) => *existing = consumable.clone(),
                None => into.consumables.push(consumable.clone()),
            }
        }
        Content::ResearchNode(node) => {
            match into
                .research_nodes
                .iter_mut()
                .find(|existing| existing.id == node.id)
            {
                Some(existing) => *existing = node.clone(),
                None => into.research_nodes.push(node.clone()),
            }
        }
        Content::Encounter(encounter) => {
            match into.encounters.iter_mut().find(|e| e.id == encounter.id) {
                Some(existing) => *existing = encounter.clone(),
                None => into.encounters.push(encounter.clone()),
            }
        }
        Content::MusicTrack(track) => {
            match into.music_tracks.iter_mut().find(|t| t.id == track.id) {
                Some(existing) => *existing = track.clone(),
                None => into.music_tracks.push(track.clone()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::world::CommandQueue;
    use nova_gameplay::prelude::{AssetRef, EncounterSpawnOverrides};
    use nova_scenario::prelude::{InterfaceFeatureType, ScenarioConfig, ScenarioWorldType};
    use nova_ship::prelude::{BaseSectionConfig, HullSectionConfig, SectionKind};

    use super::*;

    fn section(id: &str, health: f32) -> SectionConfig {
        SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                health,
                ..Default::default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        }
    }

    /// A later content item with the same section id overlays the earlier one
    /// (last-wins) instead of appending a shadowed duplicate, and does so
    /// in-place so the palette order is preserved. This is the seam mods rely
    /// on, mirroring the scenario map's insert-overlay.
    #[test]
    fn later_section_overlays_earlier_by_id_in_place() {
        // Base bundle: two sections in palette order. Mod bundle: overlays
        // "hull" with a new health, leaves "thruster" alone.
        let base = [
            Content::Section(Box::new(section("hull", 100.0))),
            Content::Section(Box::new(section("thruster", 50.0))),
        ];
        let modded = [Content::Section(Box::new(section("hull", 999.0)))];

        let outcome = merge_bundles([base.iter(), modded.iter()]);

        // No duplicate appended: still two sections, original order kept.
        let sections = outcome.sections;
        assert_eq!(sections.len(), 2, "overlay must replace, not append");
        assert_eq!(sections[0].base.id, "hull", "palette order preserved");
        assert_eq!(sections[1].base.id, "thruster");
        // Last-wins: the overlaid value took effect.
        assert_eq!(sections[0].base.health, 999.0, "later section must win");
    }

    /// A live re-merge replaces what CONTENT publishes and leaves everything
    /// else alone.
    ///
    /// Scenarios are the one merged registry code also writes into - the
    /// editor's sandbox, a probe fixture - and a re-merge runs whenever an
    /// enabled mod's bundle lands after the first pass. Rebuilding the whole
    /// resource deleted those entries, and the scenario they named stopped
    /// existing mid-run. A chapter a previous merge published still goes when
    /// the mod behind it does.
    #[test]
    fn a_re_merge_keeps_the_scenarios_no_bundle_published() {
        let scenario = |id: &str, name: &str| {
            ScenarioConfig::new(
                id.to_string(),
                name,
                AssetRef::from("dep://base/textures/cubemap.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        };
        let publish = |world: &mut World, ids: &[&str]| {
            let mut queue = CommandQueue::default();
            let mut scenarios = GameScenarios::default();
            for id in ids {
                scenarios.insert(id.to_string(), scenario(id, "content"));
            }
            publish_scenarios(&mut Commands::new(&mut queue, world), scenarios);
            queue.apply(world);
        };

        let mut world = World::new();
        publish(&mut world, &["chapter_one", "from_a_mod"]);

        // Code registers a scenario of its own, beside the merged ones.
        world
            .resource_mut::<GameScenarios>()
            .insert("sandbox".to_string(), scenario("sandbox", "sandbox"));

        // The mod is switched off and its bundle drops out of the re-merge.
        publish(&mut world, &["chapter_one"]);

        let live = world.resource::<GameScenarios>();
        assert!(
            live.contains_key("sandbox"),
            "a scenario no bundle published survives the re-merge: {:?}",
            live.keys().collect::<Vec<_>>(),
        );
        assert!(live.contains_key("chapter_one"), "content is republished");
        assert!(
            !live.contains_key("from_a_mod"),
            "a chapter the last merge published goes when its bundle does",
        );
    }

    /// A later scenario with the same id overlays the earlier one, same as
    /// sections - the two kinds must behave identically under overlay.
    #[test]
    fn later_scenario_overlays_earlier_by_id() {
        let id = "shakedown_run".to_string();
        let base = ScenarioConfig::new(
            id.clone(),
            "base",
            AssetRef::from("dep://base/textures/cubemap.png".to_string()),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        );
        let mut modded = base.clone();
        modded.name = "modded".to_string();
        let base = [Content::Scenario(base)];
        let modded = [Content::Scenario(modded)];

        let outcome = merge_bundles([base.iter(), modded.iter()]);

        assert_eq!(outcome.scenarios.len(), 1, "overlay must replace, not add");
        assert_eq!(
            outcome.scenarios.get(&id).unwrap().name,
            "modded",
            "later scenario must win"
        );
    }

    /// A mod adds a lesson to a base category and replaces a base lesson by
    /// declaring its id.
    ///
    /// A lesson id denotes a stable learning outcome, because persisted
    /// progress is keyed by it: a replacement may change every word and the
    /// picture, but the player who already read that lesson has still read it.
    /// So the overlay is by id, in place, like every other content kind.
    #[test]
    fn a_mod_overlays_a_base_lesson_by_id_and_adds_its_own() {
        let lesson = |id: &str, category, order, title: &str| {
            Content::Lesson(nova_training::prelude::Lesson {
                id: id.to_string(),
                category,
                order,
                title: title.to_string(),
                media: nova_training::prelude::LessonMedia::Image {
                    image: AssetRef::from("self://training/x.png".to_string()),
                    alt: "a still".to_string(),
                },
                body: "A short body.".to_string(),
                actions: vec![],
                wiki_path: "wiki/flight".to_string(),
                practice: None,
                proven_by: vec![],
                field_notes: vec![],
            })
        };
        use nova_training::prelude::LessonCategory::{Advanced, Flight};
        let base = [lesson("flight_stop", Flight, 30, "STOP is an order")];
        let modded = [
            lesson("flight_stop", Flight, 30, "STOP, in this mod"),
            lesson("mod_ritual", Advanced, 10, "The ritual"),
        ];

        let outcome = merge_bundles([base.iter(), modded.iter()]);

        assert!(outcome.conflicts.is_empty(), "{:?}", outcome.conflicts);
        assert_eq!(
            outcome
                .lessons
                .iter()
                .map(|lesson| (lesson.id.as_str(), lesson.title.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("flight_stop", "STOP, in this mod"),
                ("mod_ritual", "The ritual"),
            ],
            "the mod's lesson must win in place, and its new one must be added",
        );
    }

    /// A mod restyles a base look by declaring a style with the same id, and
    /// adds a look of its own by declaring a new one.
    ///
    /// The overlay is what makes a style CONTENT rather than a constant: the
    /// base ships one, a mod replaces it or adds beside it, and every ship that
    /// names it by id wears whatever won.
    #[test]
    fn a_mod_overlays_a_base_style_by_id_and_adds_its_own() {
        let style = |id: &str, name: &str| {
            Content::Style(ShipStyleConfig {
                id: id.to_string(),
                name: name.to_string(),
                ..Default::default()
            })
        };
        let base = [style("industrial", "Industrial")];
        let modded = [style("industrial", "Rusted"), style("raider", "Raider")];

        let outcome = merge_bundles([base.iter(), modded.iter()]);

        assert!(outcome.conflicts.is_empty(), "{:?}", outcome.conflicts);
        assert_eq!(
            outcome
                .styles
                .iter()
                .map(|style| (style.id.as_str(), style.name.as_str()))
                .collect::<Vec<_>>(),
            vec![("industrial", "Rusted"), ("raider", "Raider")],
            "the mod's style must win in place, and its new one must be added",
        );
    }

    /// A mod rebuilds a base hull by declaring a ship with the same id, and
    /// adds a hull of its own by declaring a new one.
    ///
    /// The overlay is what makes a ship CONTENT rather than a copy: every
    /// scenario that names the corvette by id flies whatever won.
    #[test]
    fn a_mod_overlays_a_base_ship_by_id_and_adds_its_own() {
        let ship = |id: &str, name: &str| {
            Content::Ship(nova_scenario::prelude::ShipDesignPrototype {
                id: id.into(),
                name: name.to_string(),
                design: nova_scenario::prelude::ShipDesign::default(),
            })
        };
        let base = [ship("interceptor", "Interceptor")];
        let modded = [
            ship("interceptor", "Rusted Interceptor"),
            ship("raider", "Raider"),
        ];

        let outcome = merge_bundles([base.iter(), modded.iter()]);

        assert!(outcome.conflicts.is_empty(), "{:?}", outcome.conflicts);
        assert_eq!(
            outcome
                .ships
                .iter()
                .map(|ship| (ship.id.as_str(), ship.name.as_str()))
                .collect::<Vec<_>>(),
            vec![("interceptor", "Rusted Interceptor"), ("raider", "Raider")],
            "the mod's hull must win in place, and its new one must be added",
        );
    }

    #[test]
    fn a_mod_overlays_a_base_encounter_by_id_and_adds_its_own() {
        use nova_gameplay::prelude::{EncounterPlayerType, EncounterType};

        let encounter = |id: &str, weight: u32| {
            Content::Encounter(EncounterDesign {
                id: id.into(),
                weight,
                player: EncounterPlayerType::Any,
                kind: EncounterType::Derelict(EncounterSpawnOverrides::default()),
            })
        };
        let base = [encounter("base/ambush", 2), encounter("base/find", 3)];
        let modded = [encounter("base/ambush", 9), encounter("mod/find", 1)];

        let outcome = merge_bundles([base.iter(), modded.iter()]);

        assert!(outcome.conflicts.is_empty(), "{:?}", outcome.conflicts);
        let merged = GameEncounters::new(outcome.encounters);
        assert_eq!(
            merged
                .iter()
                .map(|design| (design.id.as_str(), design.weight))
                .collect::<Vec<_>>(),
            vec![("base/ambush", 9), ("base/find", 3), ("mod/find", 1)],
            "the mod's weight must win and its new encounter must be added, in id order",
        );
    }

    /// A later bundle (a mod) overlays an earlier bundle (the base) by id:
    /// last-wins across bundles, with a fresh section left added. No conflicts -
    /// same id in DIFFERENT bundles is the intended overlay, not an error.
    #[test]
    fn merge_bundles_overlays_later_bundle_by_id() {
        let base = [
            Content::Section(Box::new(section("hull", 100.0))),
            Content::Section(Box::new(section("thruster", 50.0))),
        ];
        let modded = [
            // Overrides the base hull by id.
            Content::Section(Box::new(section("hull", 999.0))),
            // Adds a brand-new section.
            Content::Section(Box::new(section("shield", 25.0))),
        ];

        let outcome = merge_bundles([base.iter(), modded.iter()]);

        assert!(
            outcome.conflicts.is_empty(),
            "same id across bundles is overlay, not a conflict: {:?}",
            outcome.conflicts
        );
        // hull overlaid in place (order preserved), thruster kept, shield appended.
        assert_eq!(
            outcome
                .sections
                .iter()
                .map(|s| s.base.id.as_str())
                .collect::<Vec<_>>(),
            vec!["hull", "thruster", "shield"]
        );
        assert_eq!(
            outcome.sections[0].base.health, 999.0,
            "the mod's hull must win over the base's"
        );
    }

    /// Dependency order drives the merge: a DEPENDENT mod overlays its
    /// DEPENDENCY, so the topological order (dependency before dependent) must
    /// merge the dependent LAST even when it comes FIRST in catalog order. This
    /// is `register_bundles`'s ordering step (`topological_order` +
    /// `merge_bundles`) in miniature; without the topo reorder the merge would
    /// keep catalog order and the dependency would wrongly win.
    #[test]
    fn dependency_order_merges_a_dependent_after_its_dependency() {
        use nova_mod_format::deps::{topological_order, DepGraph};

        // `dependent` (id "mod") overrides the `hull` section that `dependency`
        // (id "dep") defines. Catalog/input order lists the dependent FIRST.
        let dependency = vec![Content::Section(Box::new(section("hull", 100.0)))];
        let dependent = vec![Content::Section(Box::new(section("hull", 999.0)))];
        let bundles: HashMap<&str, &Vec<Content>> =
            HashMap::from([("dep", &dependency), ("mod", &dependent)]);
        let ids = vec!["mod".to_string(), "dep".to_string()];
        let graph: DepGraph = HashMap::from([("mod".to_string(), vec!["dep".to_string()])]);

        let topo = topological_order(&ids, &graph);
        assert!(!topo.cycle);
        assert_eq!(topo.order, vec!["dep".to_string(), "mod".to_string()]);

        let outcome = merge_bundles(topo.order.iter().map(|id| bundles[id.as_str()].iter()));
        assert_eq!(outcome.sections.len(), 1);
        assert_eq!(
            outcome.sections[0].base.health, 999.0,
            "the dependent overlays its dependency regardless of catalog order"
        );
    }

    /// The SAME id twice within ONE bundle is a conflict: the first is kept, the
    /// duplicate is skipped and recorded. This is the "intra-bundle duplicate is
    /// an error" rule (surfaced loudly by the caller), distinct from cross-bundle
    /// overlay.
    #[test]
    fn merge_bundles_intra_bundle_duplicate_is_a_conflict() {
        let bundle = [
            Content::Section(Box::new(section("hull", 100.0))),
            // Duplicate id in the SAME bundle - a conflict, not an overlay.
            Content::Section(Box::new(section("hull", 999.0))),
        ];

        let outcome = merge_bundles([bundle.iter()]);

        assert_eq!(outcome.sections.len(), 1, "the duplicate must be skipped");
        assert_eq!(
            outcome.sections[0].base.health, 100.0,
            "the FIRST occurrence is kept within a bundle"
        );
        assert_eq!(outcome.conflicts.len(), 1, "the conflict is recorded");
        assert!(
            outcome.conflicts[0].contains("hull"),
            "the conflict names the offending id: {}",
            outcome.conflicts[0]
        );
    }

    /// A bundle `id` depending on `dependencies`, with no content handles: the
    /// digest reads the flattened items beside it, never the handles.
    fn bundle(id: &str, dependencies: &[&str]) -> BundleAsset {
        BundleAsset {
            content: Vec::new(),
            nova_files: Vec::new(),
            meta: nova_modding::prelude::ModMeta {
                dependencies: dependencies.iter().map(ToString::to_string).collect(),
                ..Default::default()
            },
            new_game_scenario: None,
            training_scenario: None,
            rock_designs: None,
            resources: Vec::new(),
            resource_base: format!("mods/{id}"),
        }
    }

    fn sections(sections: &[(&str, f32)]) -> Vec<Content> {
        sections
            .iter()
            .map(|(id, health)| Content::Section(Box::new(section(id, *health))))
            .collect()
    }

    fn digest(bundles: &[LoadedBundle<'_>]) -> ContentCatalogDigest {
        content_catalog_digest(bundles, None, &BTreeMap::new())
            .expect("the catalog has a canonical form")
    }

    #[test]
    fn a_changed_section_under_the_same_mod_ids_changes_the_catalog_digest() {
        let (base, extra) = (bundle("base", &[]), bundle("extra", &[]));
        let before = [
            ("base", &base, sections(&[("hull", 100.0)])),
            ("extra", &extra, sections(&[("plate", 50.0)])),
        ];
        let after = [
            ("base", &base, sections(&[("hull", 100.0)])),
            ("extra", &extra, sections(&[("plate", 51.0)])),
        ];

        assert_ne!(digest(&before), digest(&after));
    }

    /// Merge order and authored order only decide an overlay. Where no id is
    /// defined twice, neither moves the digest.
    #[test]
    fn the_catalog_digest_ignores_bundle_and_item_order() {
        let (base, a, b) = (bundle("base", &[]), bundle("a", &[]), bundle("b", &[]));
        let forward = [
            (
                "base",
                &base,
                sections(&[("hull", 100.0), ("thruster", 50.0)]),
            ),
            ("a", &a, sections(&[("a_hull", 10.0), ("a_plate", 20.0)])),
            ("b", &b, sections(&[("b_hull", 30.0)])),
        ];
        let backward = [
            (
                "base",
                &base,
                sections(&[("thruster", 50.0), ("hull", 100.0)]),
            ),
            ("b", &b, sections(&[("b_hull", 30.0)])),
            ("a", &a, sections(&[("a_plate", 20.0), ("a_hull", 10.0)])),
        ];

        assert_eq!(digest(&forward), digest(&backward));
    }

    /// Two mods that define one id with the same payload: the merge order
    /// decides whose definition is effective, and the digest names it.
    #[test]
    fn the_catalog_digest_follows_the_mod_whose_overlay_wins() {
        let (base, a, b) = (bundle("base", &[]), bundle("a", &[]), bundle("b", &[]));
        let merged = |order: [&str; 2]| {
            let loaded: Vec<LoadedBundle<'_>> = std::iter::once(("base", &base, Vec::new()))
                .chain(order.map(|id| {
                    let asset = if id == "a" { &a } else { &b };
                    (id, asset, sections(&[("hull", 100.0)]))
                }))
                .collect();
            digest(&loaded)
        };

        assert_eq!(merged(["a", "b"]), merged(["a", "b"]));
        assert_ne!(merged(["a", "b"]), merged(["b", "a"]));
    }

    /// A non-finite stat has no canonical form, so the catalog refuses it
    /// rather than hash it as the same bytes as any other non-finite value.
    #[test]
    fn a_non_finite_stat_is_refused_before_the_catalog_is_hashed() {
        let base = bundle("base", &[]);
        for health in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let fault = content_catalog_digest(
                &[("base", &base, sections(&[("hull", health)]))],
                None,
                &BTreeMap::new(),
            )
            .expect_err("a non-finite health must be refused");
            assert!(
                fault.starts_with("section 'hull' from mod 'base': ")
                    && fault.contains("Section.base.health is"),
                "the fault names the item, the mod and the field: {fault}"
            );
        }
    }
}
