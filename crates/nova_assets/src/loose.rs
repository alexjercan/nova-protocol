//! Scenarios read from a LOOSE `*.nova` file on disk, outside any bundle.
//!
//! The bundle pipeline is how installed content reaches a registry; this is the
//! door for a file that is not installed at all - a scenario somebody is
//! authoring or measuring. Change it when the on-disk content format changes.
//!
//! Native only: it reads the filesystem directly instead of going through the
//! asset server, which is what lets a caller name a path outside the asset root.

/// Glob-import surface for loose-file content.
pub mod prelude {
    pub use super::read_loose_scenarios;
}

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use nova_mod_format::BundleManifest;
use nova_scenario::prelude::ScenarioConfig;

use crate::mod_refs::{resolve_serialized_refs, RefScope};

/// Read one `*.nova` file and return the [`ScenarioConfig`]s in it, in file
/// order. The file holds scenarios only: a design it declared would load in no
/// catalog. A local engine rule also requires a compiled bundle and is refused.
///
/// `self://` references resolve against the nearest ENCLOSING bundle, found by
/// walking up for a `*.bundle.nova` - the same folder the merge would have
/// resolved them against, so a file that ships inside a bundle measures with
/// its own art. With no enclosing bundle (or with the file outside any `assets`
/// dir) the refs are left literal and fail loudly at load, which is the honest
/// answer: nothing on disk says where they point.
///
/// `dep://` references are always left literal. Reaching into another mod needs
/// that mod's declared, resolved dependency graph, and a loose file has none.
pub fn read_loose_scenarios(path: &Path) -> Result<Vec<ScenarioConfig>, String> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file = nova_lang::parser::parse_nova(&source)
        .map_err(|e| format!("{}: not a .nova file: {e}", path.display()))?;
    let items = file
        .decls
        .iter()
        .map(|decl| match decl {
            nova_lang::ast::Decl::Scenario(scenario) => {
                crate::merge::nova::scenario(None, scenario)
                    .map_err(|e| format!("{}: {e}", path.display()))
            }
            _ => Err(format!(
                "{}: a loose file holds scenarios only",
                path.display()
            )),
        })
        .collect::<Result<Vec<ScenarioConfig>, String>>()?;
    let owner = enclosing_bundle(path);
    let no_deps_declared = HashSet::new();
    let no_deps = HashMap::new();
    let scenarios: Vec<ScenarioConfig> = items
        .into_iter()
        .map(|scenario| match &owner {
            Some(owner) => {
                resolve_serialized_refs(
                    &scenario,
                    &RefScope {
                        self_base: &owner.resource_base,
                        self_resources: &owner.resources,
                        declared_deps: &no_deps_declared,
                        deps: &no_deps,
                    },
                )
                .0
            }
            None => scenario,
        })
        .collect();
    if scenarios.is_empty() {
        return Err(format!("{}: holds no Scenario item", path.display()));
    }
    Ok(scenarios)
}

/// The bundle a loose file sits inside: where its `self://` refs point, and
/// which files that bundle declares.
struct LooseOwner {
    /// Asset-path prefix of the bundle folder, e.g. `base` or `mods/<id>`.
    resource_base: String,
    /// The manifest's declared `resources`, the same membership gate the merge
    /// applies - an undeclared `self://` stays literal here too.
    resources: Vec<String>,
}

/// Walk up from `path` for a directory holding a `*.bundle.nova`, and describe it
/// as the file's owner.
fn enclosing_bundle(path: &Path) -> Option<LooseOwner> {
    let mut dir = path.parent()?.to_path_buf();
    loop {
        if let Some(manifest) = bundle_manifest_in(&dir) {
            return Some(LooseOwner {
                resource_base: asset_prefix(&dir)?,
                resources: manifest.resources,
            });
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn bundle_manifest_in(dir: &Path) -> Option<BundleManifest> {
    let entry = std::fs::read_dir(dir).ok()?.flatten().find(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.ends_with(".bundle.nova"))
    })?;
    let bytes = std::fs::read(entry.path()).ok()?;
    nova_modding::parse_manifest(&bytes).ok()
}

/// The asset-path prefix of `dir`: everything after the LAST `assets`
/// component. `None` when the path holds no `assets` component, because then
/// nothing says how the asset server would address the folder.
fn asset_prefix(dir: &Path) -> Option<String> {
    let parts: Vec<&str> = dir
        .components()
        .filter_map(|part| match part {
            std::path::Component::Normal(part) => part.to_str(),
            _ => None,
        })
        .collect();
    let assets = parts.iter().rposition(|part| *part == "assets")?;
    Some(parts[assets + 1..].join("/"))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A bundle tree on disk: `<tmp>/assets/<id>/` with a manifest and a
    /// content file, mirroring how shipped content is laid out.
    fn bundle_tree(name: &str, resources: &[&str], content: &str) -> PathBuf {
        let root = std::env::temp_dir()
            .join(format!("nova_loose_{}", std::process::id()))
            .join(name);
        let dir = root.join("assets").join("some_bundle");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(dir.join("scenarios")).unwrap();
        let resources = resources
            .iter()
            .map(|r| format!("\"{r}\""))
            .collect::<Vec<_>>()
            .join(", ");
        std::fs::write(
            dir.join("some_bundle.bundle.nova"),
            format!("bundle {{ content = [], resources = [{resources}] }}"),
        )
        .unwrap();
        let file = dir.join("scenarios").join("thing.nova");
        std::fs::write(&file, content).unwrap();
        file
    }

    const TWO: &str = r#"
scenario loose/first {
  name = "First"
  description = ""
  cubemap = "self://textures/sky.png"
  world = void(interface = [map, hull, inventory])
}
scenario loose/second {
  name = "Second"
  description = ""
  cubemap = "base/textures/cubemap.png"
  world = void(interface = [map, hull, inventory])
}
"#;

    #[test]
    fn a_loose_file_yields_its_scenarios_in_file_order() {
        let file = bundle_tree("order", &["textures/sky.png"], TWO);
        let scenarios = read_loose_scenarios(&file).unwrap();
        let ids: Vec<&str> = scenarios.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["loose/first", "loose/second"]);
    }

    /// The whole reason a shipped scenario is measurable by path: its art is
    /// named `self://`, and a loose read that left those literal would measure
    /// a scene with no textures in it.
    #[test]
    fn self_refs_resolve_against_the_enclosing_bundle() {
        let file = bundle_tree("refs", &["textures/sky.png"], TWO);
        let scenarios = read_loose_scenarios(&file).unwrap();
        let skybox = format!("{:?}", scenarios[0].cubemap);
        assert!(
            skybox.contains("some_bundle/textures/sky.png"),
            "the ref resolves against the bundle folder's asset prefix: {skybox}"
        );
        assert!(!skybox.contains("self://"), "{skybox}");
    }

    /// The merge's membership gate applies here too: an undeclared resource is
    /// left literal rather than silently pointed somewhere.
    #[test]
    fn an_undeclared_self_ref_stays_literal() {
        let file = bundle_tree("undeclared", &[], TWO);
        let scenarios = read_loose_scenarios(&file).unwrap();
        assert!(
            format!("{:?}", scenarios[0].cubemap).contains("self://textures/sky.png"),
            "{:?}",
            scenarios[0].cubemap
        );
    }

    #[test]
    fn loose_load_refuses_engine_rules_and_authoring_keeps_them_as_source() {
        let source = r#"
scenario loose/rule {
  name = "Rule"
  description = ""
  cubemap = "base/textures/cubemap.png"
  world = void(interface = [])
  on OnDestroyed {
    spawn_canister(cargo = entity.cargo)
  }
}
"#;
        let file = bundle_tree("rule", &[], source);
        let error = read_loose_scenarios(&file).unwrap_err();
        assert!(
            error.contains("engine `on OnDestroyed` at 7:3 requires a compiled bundle"),
            "{error}"
        );
        let parsed = nova_lang::parser::parse_nova(source).unwrap();
        let lifted = crate::merge::lift::lift_nova_file(&parsed);
        assert!(lifted.content.is_empty());
        assert_eq!(lifted.kept, parsed.decls);
    }

    #[test]
    fn station_price_multiplier_reads_from_nova_and_writes_back() {
        use nova_scenario::prelude::EventActionConfig;

        let file = bundle_tree(
            "prices",
            &[],
            r#"
scenario loose/prices {
  name = "Free parts"
  description = ""
  cubemap = "base/textures/cubemap.png"
  world = void(interface = [])
  on OnStart {
    set_station_price_multiplier(station = "depot", multiplier = 0)
  }
}
"#,
        );
        let scenarios = read_loose_scenarios(&file).unwrap();
        let [EventActionConfig::SetStationPriceMultiplier(action)] =
            scenarios[0].events[0].actions.as_slice()
        else {
            panic!("{:?}", scenarios[0].events);
        };
        assert_eq!((&*action.station, action.multiplier), ("depot", 0.0));
        let decl = crate::merge::lift::nova_scenario_decl(&scenarios[0]).unwrap();
        let written = format!("{:?}", decl.handlers[0].actions[0]);
        assert!(
            written.contains("set_station_price_multiplier"),
            "{written}"
        );
        assert!(written.contains("depot"), "{written}");
    }

    #[test]
    fn a_research_grant_reads_from_nova_and_writes_back() {
        use nova_scenario::prelude::EventActionConfig;

        let source = r#"
scenario loose/hack {
  name = "Hack"
  description = ""
  cubemap = "base/textures/cubemap.png"
  world = void(interface = [])
  on OnStart {
    grant_research(node = "base/pdc_ammo")
  }
}
"#;
        let file = bundle_tree("hack", &[], source);
        let scenarios = read_loose_scenarios(&file).unwrap();
        let [EventActionConfig::GrantResearch(grant)] = scenarios[0].events[0].actions.as_slice()
        else {
            panic!("{:?}", scenarios[0].events);
        };
        assert_eq!(grant.node.as_str(), "base/pdc_ammo");

        let decl = crate::merge::lift::nova_scenario_decl(&scenarios[0]).unwrap();
        let written = format!("{:?}", decl.handlers[0].actions[0]);
        assert!(
            written.contains("grant_research") && written.contains("base/pdc_ammo"),
            "{written}"
        );
    }

    #[test]
    fn a_pick_reads_from_nova_and_writes_back() {
        use nova_scenario::prelude::EventActionConfig;

        let source = r#"
scenario loose/spotted {
  name = "Spotted"
  description = ""
  cubemap = "base/textures/cubemap.png"
  world = void(interface = [])
  on OnStart {
    pick_one(choices = [
      narrative_cue(speaker = "WICK", text = "One."),
      narrative_cue(speaker = "WICK", text = "Two."),
    ])
  }
}
"#;
        let file = bundle_tree("spotted", &[], source);
        let scenarios = read_loose_scenarios(&file).unwrap();
        let [EventActionConfig::PickOne(pick)] = scenarios[0].events[0].actions.as_slice() else {
            panic!("{:?}", scenarios[0].events);
        };
        assert!(
            matches!(
                pick.choices.as_slice(),
                [EventActionConfig::NarrativeCue(one), EventActionConfig::NarrativeCue(two)]
                    if one.text == "One." && two.text == "Two."
            ),
            "{:?}",
            pick.choices
        );

        let decl = crate::merge::lift::nova_scenario_decl(&scenarios[0]).unwrap();
        let written = format!("{:?}", decl.handlers[0].actions[0]);
        assert!(
            written.contains("pick_one") && written.contains("narrative_cue"),
            "{written}"
        );
    }

    #[test]
    fn a_file_without_a_scenario_is_an_error_not_an_empty_list() {
        let file = bundle_tree("empty", &[], "");
        let error = read_loose_scenarios(&file).unwrap_err();
        assert!(error.contains("holds no Scenario item"), "{error}");
    }

    #[test]
    fn a_missing_or_malformed_file_says_which() {
        let missing = std::env::temp_dir().join("nova_loose_absent.nova");
        let _ = std::fs::remove_file(&missing);
        assert!(read_loose_scenarios(&missing).is_err());

        let file = bundle_tree("bad", &[], "not nova at all");
        let error = read_loose_scenarios(&file).unwrap_err();
        assert!(error.contains("not a .nova file"), "{error}");
    }

    #[test]
    fn the_asset_prefix_is_everything_after_the_last_assets_dir() {
        assert_eq!(
            asset_prefix(Path::new("/repo/assets/base")).as_deref(),
            Some("base")
        );
        assert_eq!(
            asset_prefix(Path::new("/repo/assets/mods/my_mod")).as_deref(),
            Some("mods/my_mod")
        );
        assert_eq!(asset_prefix(Path::new("/tmp/loose")), None);
    }
}
