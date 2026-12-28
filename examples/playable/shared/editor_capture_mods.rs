//! Additional local projects for the Mod Hub captures.

/// Install two sample projects in this capture's isolated profile.
pub fn install() {
    // The batch capture runner can supply a shared cache. Use this example's
    // own profile so repeated hub captures show the same projects.
    let profile = std::env::var_os(nova_assets::storage::CONFIG_ROOT_ENV)
        .expect("isolate the editor profile before installing capture projects");
    std::env::set_var(
        nova_assets::mod_cache::MOD_CACHE_ROOT_ENV,
        std::path::PathBuf::from(profile).join("data"),
    );

    for (id, namespace, name) in [
        ("editor_belt-patrol", "belt_patrol", "Belt Patrol"),
        ("editor_freight-route", "freight_route", "Freight Route"),
    ] {
        let bundle = format!("{namespace}.bundle.nova");
        let file = format!("{namespace}.nova");
        let manifest = format!(
            r#"bundle {{
    content = ["{file}"],
    meta = {{
        name = "{name}",
        description = "A sample scenario project.",
        author = "",
        version = "0.1.0",
        dependencies = [],
        icon = none,
        screenshots = [],
    }},
}}"#
        );
        let scenario = format!(
            r#"scenario {namespace}/range {{
  name = "{name}"
  description = "A sample scenario project."
  role = backdrop
  cubemap = "dep://base/textures/cubemap.png"
  world = void(interface = [])
}}"#
        );
        nova_assets::mod_cache::prelude::install_editor_project(
            id,
            namespace,
            "0.1.0",
            &bundle,
            &[
                (bundle.clone(), manifest.into_bytes()),
                (file, scenario.into_bytes()),
            ],
        )
        .expect("install a sample project for the Mod Hub capture");
    }
}
