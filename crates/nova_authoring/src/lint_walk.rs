//! The content-lint walk: reads a mod tree (or single target) off disk, parses
//! every bundle's content, runs the reference/geometry, balance and
//! input-overlap checks, and assembles the unified
//! [`ContentReport`]. Used by the
//! `content lint` CLI and the CI gate test; not part of the game runtime.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};

use nova_assets::{
    items::{item_pack_faults, ItemPack},
    GameplayAssetType,
};
use nova_events::prelude::{Meters3, SectorCoord, WorldExtentType};
use nova_gameplay::prelude::{
    CargoDesign, EncounterDesign, GameItems, GameRecipes, GameResearchTree, ItemDesign, JobDesign,
    RecipeDesign, ResearchNodeDesign, SectionClass, ShipRoleType,
};
use nova_input::prelude::InputSource;
use nova_lang::{
    ast::NovaFile,
    compile::{compile_world, DeclarationSource, ModPackage},
    parser::parse_nova,
};
use nova_mod_format::{
    deps::{transitive_deps, DepGraph},
    is_nova_content_path, is_presentation_path, BundleManifest, BASE_MOD_ID,
};
use nova_modding::prelude::ContentDeclarationType;
use nova_scenario::prelude::{
    lint_campaign, lint_scenario, lint_scenario_music, lint_ship_design_config, lint_start_role,
    lint_station_design, CampaignConfig, EventActionConfig, EventConfig, GeneratedWorldConfig,
    KnownAsteroidDesigns, KnownSections, KnownShipDesigns, KnownStationDesigns, LintIssue,
    LintSeverity, MusicTrackDesign, ScenarioConfig, ScenarioObjectKind, ScenarioWorldType,
    SectionSource, ShipDesignPrototype, ShipDesignSource, SpaceshipConfig, SpaceshipController,
    StartRole, StationDesignPrototype,
};
use nova_ship::prelude::{
    flight_rig_reserved_sources, shared_section_sources, DecorTintType, FactionPaletteConfig,
    GameStyles, SectionConfig, ShipStyleConfig,
};
use nova_sound::loudness::{measure_clip, SOUND_EXTENSIONS};
use nova_training::prelude::{
    lint_lessons, unused_practice_ranges, Lesson, LessonIssue, LessonSeverity,
};
use nova_ui::theme::{lint_theme, UiThemeConfig};
use nova_world_base::prelude::{
    ShipPartFault, ShipPartPack, ShipPartSnapshot, OPEN_WORLD_BOUNDS_RADIUS_MAX,
    OPEN_WORLD_SECTOR_EDGE,
};

use crate::{
    balance::{BalanceAck, BALANCE_ACKS_FILE},
    content_report::{
        AckedFinding, Category, ContentReport, CreativeMap, Finding, Severity as ReportSeverity,
    },
};

/// The two report walks (`collect_*`), the two issue-only walks (`lint_*`),
/// the target resolver, the balance-input view of a walked tree and the
/// generated-ship part packs of repo bundles.
pub mod prelude {
    pub use super::{
        audit_bundles, collect_target, collect_tree, lint_content_tree, lint_target,
        repo_research_tree, repo_ship_part_packs, resolve_target, tree_acks, AuditBundle,
    };
}

/// One walked bundle: its id (directory-derived), manifest, parsed content
/// items, and the section / scenario views derived from them.
struct WalkedBundle {
    id: String,
    /// The bundle's root on disk, where its `self://` assets resolve.
    dir: PathBuf,
    manifest: BundleManifest,
    items: Vec<ItemDesign>,
    sections: Vec<SectionConfig>,
    ships: Vec<ShipDesignPrototype>,
    stations: Vec<StationDesignPrototype>,
    start_roles: Vec<StartRole>,
    job_designs: Vec<JobDesign>,
    cargo_tables: Vec<CargoDesign>,
    recipes: Vec<RecipeDesign>,
    research_nodes: Vec<ResearchNodeDesign>,
    encounters: Vec<EncounterDesign>,
    music_tracks: Vec<MusicTrackDesign>,
    scenarios: Vec<ScenarioConfig>,
    campaigns: Vec<CampaignConfig>,
    lessons: Vec<Lesson>,
    ui_themes: Vec<UiThemeConfig>,
    styles: Vec<ShipStyleConfig>,
    palettes: Vec<FactionPaletteConfig>,
    /// Every parsed content item paired with the bundle-relative file it was
    /// read from (a bundle lists several content files). Kept so the
    /// mod-relative `self://` resource-ref check can see every kind, and so
    /// the unified report can point each finding at its source file.
    content: Vec<(String, LintAsset)>,
    nova: Vec<(String, Result<NovaFile, String>)>,
    nova_errors: Vec<(String, String, String)>,
    /// `*.content.nova` files that do not parse as presentation, as (file,
    /// message). A gameplay kind in a presentation file lands here: lint reports it as an
    /// error the way load refuses it.
    content_errors: Vec<(String, String)>,
    /// The `.nova` asteroids this bundle sees with what it depends on: what a
    /// scenario rock's `design` must name. Empty when that world did not
    /// compile.
    asteroids: KnownAsteroidDesigns,
    /// The balance findings this bundle's author declared intended, read from
    /// its own [`BALANCE_ACKS_FILE`]. Empty when the file is absent - most
    /// bundles ack nothing.
    acks: Vec<BalanceAck>,
    /// Every declared sound resource that cannot be read, decoded or heard,
    /// with the reason. Measured when the bundle is read, because that is
    /// where its files are on disk.
    sound_faults: Vec<(String, String)>,
}

enum LintAsset {
    Content(Box<ContentDeclarationType>),
    Gameplay(Box<GameplayAssetType>),
}

impl LintAsset {
    fn identity(&self) -> (&'static str, &str) {
        match self {
            Self::Content(asset) => (asset.kind(), asset.id()),
            Self::Gameplay(asset) => (asset.kind(), asset.id()),
        }
    }
}

impl WalkedBundle {
    /// The bundle-relative file of an authored element of this kind.
    fn file_of(&self, kind: &str, element_id: &str) -> Option<&str> {
        self.content.iter().find_map(|(file, item)| {
            (item.identity() == (kind, element_id)).then_some(file.as_str())
        })
    }
}

/// The workspace root (this crate sits at `crates/nova_authoring`).
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Parse the single `*.bundle.nova` at `dir`'s root plus its content
/// files. Panics with a readable message on an unreadable file or manifest.
/// A content file that does not parse is kept as a lint error, because an
/// author can write one (a gameplay kind in a presentation file) and lint must name it.
fn read_bundle(id: &str, dir: &Path) -> WalkedBundle {
    let manifest_path = std::fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("read {}: {err}", dir.display()))
        .filter_map(|e| Some(e.ok()?.path()))
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(".bundle.nova"))
        })
        .unwrap_or_else(|| panic!("{} has no *.bundle.nova at its root", dir.display()));
    let manifest = nova_mod_format::parse_bundle(
        &std::fs::read_to_string(&manifest_path)
            .unwrap_or_else(|err| panic!("read {}: {err}", manifest_path.display())),
    )
    .unwrap_or_else(|err| panic!("parse {}: {err}", manifest_path.display()));

    let mut content = Vec::new();
    let mut nova = Vec::new();
    let mut content_errors = Vec::new();
    for rel in &manifest.content {
        let path = dir.join(rel);
        if is_nova_content_path(rel) {
            let parsed = std::fs::read_to_string(&path)
                .map_err(|error| format!("ERR[nova_read]: {error}"))
                .and_then(|source| {
                    parse_nova(&source).map_err(|error| {
                        format!("{}: ERR[nova_parse]: {}", error.span, error.message)
                    })
                });
            nova.push((rel.clone(), parsed));
            continue;
        }
        if !is_presentation_path(rel) {
            content_errors.push((
                rel.clone(),
                "ERR[content_path]: expected a .nova content file".into(),
            ));
            continue;
        }
        let items = std::fs::read(&path)
            .map_err(|error| format!("ERR[content_read]: {error}"))
            .and_then(|bytes| {
                nova_modding::prelude::parse_content(&bytes)
                    .map_err(|error| format!("ERR[content_parse]: {error}"))
            });
        match items {
            Ok(items) => content.extend(
                items
                    .into_iter()
                    .map(|item| (rel.clone(), LintAsset::Content(Box::new(item)))),
            ),
            Err(error) => content_errors.push((rel.clone(), error)),
        }
    }
    let mut bundle = WalkedBundle {
        id: id.to_string(),
        dir: dir.to_path_buf(),
        items: Vec::new(),
        sections: Vec::new(),
        ships: Vec::new(),
        stations: Vec::new(),
        start_roles: Vec::new(),
        job_designs: Vec::new(),
        cargo_tables: Vec::new(),
        recipes: Vec::new(),
        research_nodes: Vec::new(),
        encounters: Vec::new(),
        music_tracks: Vec::new(),
        scenarios: Vec::new(),
        campaigns: Vec::new(),
        lessons: Vec::new(),
        ui_themes: Vec::new(),
        styles: Vec::new(),
        palettes: Vec::new(),
        sound_faults: sound_faults(dir, &manifest.resources),
        manifest,
        content: Vec::new(),
        nova,
        nova_errors: Vec::new(),
        content_errors,
        asteroids: KnownAsteroidDesigns::default(),
        acks: read_acks(dir),
    };
    for (file, item) in content {
        bundle.add_content(file, item);
    }
    bundle
}

impl WalkedBundle {
    fn add_content(&mut self, file: String, item: LintAsset) {
        match &item {
            LintAsset::Content(asset) => match asset.as_ref() {
                ContentDeclarationType::SectionPresentation(_)
                | ContentDeclarationType::AsteroidPresentation(_)
                | ContentDeclarationType::ShipPresentation(_)
                | ContentDeclarationType::StationPresentation(_) => {}
                ContentDeclarationType::MusicTrack(track) => self.music_tracks.push(track.clone()),
                ContentDeclarationType::Campaign(campaign) => self.campaigns.push(campaign.clone()),
                ContentDeclarationType::Lesson(lesson) => self.lessons.push(lesson.clone()),
                ContentDeclarationType::UiTheme(theme) => {
                    self.ui_themes.push(theme.as_ref().clone())
                }
                ContentDeclarationType::Style(style) => self.styles.push(style.clone()),
            },
            LintAsset::Gameplay(asset) => match asset.as_ref() {
                GameplayAssetType::Item(design) => self.items.push(design.clone()),
                GameplayAssetType::Section(section) => self.sections.push(section.as_ref().clone()),
                GameplayAssetType::Ship(ship) => self.ships.push(ship.clone()),
                GameplayAssetType::Station(station) => self.stations.push(station.clone()),
                GameplayAssetType::StartRole(role) => self.start_roles.push(role.clone()),
                GameplayAssetType::Job(job) => self.job_designs.push(job.clone()),
                GameplayAssetType::Cargo(profile) => self.cargo_tables.push(profile.clone()),
                GameplayAssetType::Recipe(recipe) => self.recipes.push(recipe.clone()),
                GameplayAssetType::ResearchNode(node) => self.research_nodes.push(node.clone()),
                GameplayAssetType::Encounter(encounter) => self.encounters.push(encounter.clone()),
                GameplayAssetType::Scenario(scenario) => self.scenarios.push(scenario.clone()),
                GameplayAssetType::Palette(palette) => self.palettes.push(palette.clone()),
            },
        }
        self.content.push((file, item));
    }
}

fn project_nova_bundles(all: &mut [WalkedBundle]) {
    // Keep only presentation assets in the inputs shared with the runtime projection.
    let content: BTreeMap<String, Vec<(String, ContentDeclarationType)>> = all
        .iter()
        .map(|walked| {
            let assets = walked
                .content
                .iter()
                .filter_map(|(file, item)| match item {
                    LintAsset::Content(asset) => Some((file.clone(), asset.as_ref().clone())),
                    LintAsset::Gameplay(_) => None,
                })
                .collect();
            (walked.id.clone(), assets)
        })
        .collect();
    for index in 0..all.len() {
        let bundle = &all[index];
        // A bundle that only dresses `.nova` content still resolves its presentations
        // against the `.nova` world it sees, or each one is an orphan.
        if bundle.nova.is_empty()
            && !content[&bundle.id].iter().any(|(_, asset)| {
                matches!(
                    asset,
                    ContentDeclarationType::SectionPresentation(_)
                        | ContentDeclarationType::AsteroidPresentation(_)
                        | ContentDeclarationType::ShipPresentation(_)
                        | ContentDeclarationType::StationPresentation(_)
                )
            })
        {
            continue;
        }
        let mut errors = Vec::new();
        let mut packages = Vec::new();
        let mut files_by_package = BTreeMap::new();
        for dependency in effective_bundles(bundle, all) {
            let mut files = Vec::new();
            let mut paths = Vec::new();
            for (file, parsed) in &dependency.nova {
                match parsed {
                    Ok(parsed) => {
                        paths.push(file.as_str());
                        files.push(parsed.clone());
                    }
                    Err(error) => errors.push((
                        dependency.id.clone(),
                        file.clone(),
                        format!("{}/{}: {error}", dependency.id, file),
                    )),
                }
            }
            // A presentation-only bundle is a package too, as at load: it carries
            // dependencies and style IDs.
            let mut dependencies = dependency.manifest.meta.dependencies.clone();
            if dependency.id != BASE_MOD_ID && !dependencies.iter().any(|dep| dep == BASE_MOD_ID) {
                dependencies.push(BASE_MOD_ID.to_string());
            }
            files_by_package.insert(dependency.id.as_str(), paths);
            packages.push(ModPackage {
                id: dependency.id.clone(),
                namespace: nova_assets::mod_cache::package_namespace(&dependency.id),
                dependencies,
                files,
                external: content[&dependency.id]
                    .iter()
                    .filter_map(|(_, asset)| asset.external_declaration())
                    .collect(),
            });
        }
        let path =
            |source: &DeclarationSource| files_by_package[source.package.as_str()][source.file];
        let diagnostic = |source: &DeclarationSource, message: String| {
            let owner = &source.package;
            let file = path(source);
            let span = source.span;
            (
                owner.clone(),
                file.to_owned(),
                format!("{owner}/{file}:{span}: {message}"),
            )
        };
        let effective = effective_bundles(bundle, all);
        let packs: Vec<nova_assets::OverridePack<'_>> = effective
            .iter()
            .map(|walked| nova_assets::OverridePack {
                id: &walked.id,
                namespace: nova_assets::mod_cache::package_namespace(&walked.id),
                dependencies: &walked.manifest.meta.dependencies,
                content: content[&walked.id].iter().map(|(_, item)| item).collect(),
            })
            .collect();
        // A presentation fault, at the content file that declares the
        // presentation.
        let presentation_fault = |fault: nova_assets::PresentationFault| {
            let file = effective
                .iter()
                .find(|walked| walked.id == fault.pack)
                .and_then(|walked| {
                    content[&walked.id].iter().find(|(_, item)| {
                        fault.target.presentation_id(item) == Some(fault.id.as_str())
                    })
                })
                .map_or_else(String::new, |(file, _)| file.clone());
            (
                fault.pack.clone(),
                file.clone(),
                format!("{}/{file}: {}", fault.pack, fault.message),
            )
        };
        let mut content = Vec::new();
        let mut asteroids = KnownAsteroidDesigns::default();
        if errors.is_empty() {
            let projected = compile_world(&packages).map(|world| {
                let presentations =
                    nova_assets::presentations(&packs, &nova_assets::nova_dressable(&world));
                (world, presentations)
            });
            match projected {
                Ok((_, Err(faults))) => {
                    errors.extend(faults.into_iter().map(presentation_fault));
                }
                Ok((world, Ok(presentations))) => {
                    asteroids = KnownAsteroidDesigns::from_world(&world);
                    match nova_assets::project_nova_gameplay(&world, &presentations) {
                        Ok(projected) => {
                            for entry in projected.content {
                                if entry.source.package != bundle.id {
                                    continue;
                                }
                                content.push((
                                    path(entry.source).to_owned(),
                                    LintAsset::Gameplay(Box::new(entry.content)),
                                ));
                            }
                        }
                        Err(error) => errors.push(diagnostic(
                            error.source,
                            format!("ERR[nova_projection]: {}", error.message),
                        )),
                    }
                }
                Err(diagnostics) => errors.extend(
                    diagnostics
                        .into_iter()
                        .map(|error| diagnostic(error.location(), error.to_string())),
                ),
            }
        }
        all[index].nova_errors = errors;
        all[index].asteroids = asteroids;
        for (file, item) in content {
            all[index].add_content(file, item);
        }
    }
}

/// Measure every declared sound resource of a bundle the way the engine does
/// when it loads one ([`nova_sound::loudness::measure_clip`]). A file that
/// cannot be read or decoded, or is silent, is a fault: the engine cannot
/// level it, and a silent cue is a cue that never plays.
fn sound_faults(dir: &Path, resources: &[String]) -> Vec<(String, String)> {
    resources
        .iter()
        .filter(|resource| {
            Path::new(resource.as_str())
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    SOUND_EXTENSIONS
                        .iter()
                        .any(|sound| extension.eq_ignore_ascii_case(sound))
                })
        })
        .filter_map(|resource| {
            let fault = match std::fs::read(dir.join(resource)) {
                Ok(bytes) => measure_clip(bytes).err()?.to_string(),
                Err(error) => format!("cannot be read: {error}"),
            };
            Some((resource.clone(), fault))
        })
        .collect()
}

/// A lesson finding in the scenario checks' own vocabulary: the report groups
/// findings by element, and a lesson id is an element like a scenario id.
fn lesson_issue(issue: LessonIssue) -> LintIssue {
    LintIssue {
        severity: match issue.severity {
            LessonSeverity::Error => LintSeverity::Error,
            LessonSeverity::Warn => LintSeverity::Warn,
        },
        scenario: issue.lesson,
        message: issue.message,
    }
}

/// A bundle's declared balance acknowledgments. Absent file = no acks; an
/// unparsable one panics like every other malformed bundle file, because a
/// silently dropped ack turns an intended exception back into a warning.
fn read_acks(dir: &Path) -> Vec<BalanceAck> {
    let path = dir.join(BALANCE_ACKS_FILE);
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Acks {
        entries: Vec<BalanceAck>,
    }

    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => panic!("read {}: {error}", path.display()),
    };
    let value = nova_lang::parser::parse_record_document(&text, "balance_acks")
        .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
    nova_lang::value::from_value::<Acks>(&value, &nova_lang::value::Surface::SERDE)
        .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()))
        .entries
}

/// Every mod directory under `parent` (one bundle per subdirectory).
fn bundle_dirs(parent: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut dirs: Vec<(String, PathBuf)> = entries
        .filter_map(|e| {
            let path = e.ok()?.path();
            if !path.is_dir() {
                return None;
            }
            let id = path.file_name()?.to_string_lossy().into_owned();
            Some((id, path))
        })
        .collect();
    dirs.sort();
    dirs
}

/// Every bundle in the repo tree, base first.
fn walk_repo_bundles() -> Vec<WalkedBundle> {
    let root = workspace_root();
    let mut bundles = vec![read_bundle(BASE_MOD_ID, &root.join("assets/base"))];
    for (id, dir) in bundle_dirs(&root.join("assets/mods")) {
        bundles.push(read_bundle(&id, &dir));
    }
    for (id, dir) in bundle_dirs(&root.join("webmods")) {
        bundles.push(read_bundle(&id, &dir));
    }
    bundles
}

/// The section prototypes and ship designs `bundle` can name: base, its
/// declared dependencies' and its own, later ids replacing earlier ones
/// ('base' is implicit and never declared). Full configs, so a caller can
/// classify a section.
fn visible_designs(
    bundle: &WalkedBundle,
    all: &[WalkedBundle],
) -> (KnownSections, KnownShipDesigns) {
    let layers = || {
        all.iter()
            .filter(|b| b.id == BASE_MOD_ID)
            .chain(
                bundle
                    .manifest
                    .meta
                    .dependencies
                    .iter()
                    .filter_map(|dep| all.iter().find(|b| b.id == *dep)),
            )
            .chain(std::iter::once(bundle))
    };
    (
        KnownSections::from_configs(layers().flat_map(|b| b.sections.iter())),
        KnownShipDesigns::from_configs(layers().flat_map(|b| b.ships.iter())),
    )
}

/// What a bounded generated world authors outside its extent, on the open
/// world's cell edge ([`OPEN_WORLD_SECTOR_EDGE`]). Errors: a player ship
/// `OnStart` spawns outside the listed cells, which the world would stream
/// around in empty space, and a `bounds` sphere whose box reaches a cell
/// not listed, so the player could stand inside the bounds and outside the
/// world. Warns: any other authored object or area outside, which stands in
/// empty space. Nothing for an unbounded or a void world.
fn extent_issues(scenario: &ScenarioConfig) -> Vec<LintIssue> {
    let ScenarioWorldType::Generated(GeneratedWorldConfig { bounds, extent, .. }) = &scenario.world
    else {
        return Vec::new();
    };
    let Some(cells) = extent.cells() else {
        return Vec::new();
    };
    let edge = OPEN_WORLD_SECTOR_EDGE;
    let id = scenario.id.as_str();
    let mut issues = Vec::new();
    if let Some(bounds) = bounds {
        let reach = Meters3::new(bounds.radius.0, bounds.radius.0, bounds.radius.0);
        let low = SectorCoord::containing(Meters3(bounds.position.0 - reach.0), edge);
        let high = SectorCoord::containing(Meters3(bounds.position.0 + reach.0), edge);
        let outside: Vec<SectorCoord> = (low.x..=high.x)
            .flat_map(|x| (low.y..=high.y).map(move |y| (x, y)))
            .flat_map(|(x, y)| (low.z..=high.z).map(move |z| SectorCoord::new(x, y, z)))
            .filter(|cell| !cells.contains(cell))
            .collect();
        if let Some(first) = outside.first() {
            issues.push(LintIssue::error(
                id,
                format!(
                    "the `bounds` sphere reaches the cell {first}, which `extent` does not list; \
                     keep the sphere inside the extent cells"
                ),
            ));
        }
    }
    for event in &scenario.events {
        for action in &event.actions {
            action.walk(&mut |action| {
                let (object, position, player) = match action {
                    EventActionConfig::SpawnScenarioObject(config) => (
                        &config.base.id,
                        config.base.position,
                        matches!(
                            &config.kind,
                            ScenarioObjectKind::Spaceship(SpaceshipConfig {
                                controller: SpaceshipController::Player(_),
                                ..
                            })
                        ),
                    ),
                    EventActionConfig::CreateScenarioArea(config) => {
                        (&config.id, config.position, false)
                    }
                    _ => return,
                };
                let cell = SectorCoord::containing(position, edge);
                if extent.contains(cell) {
                    return;
                }
                issues.push(if player && event.name == EventConfig::OnStart {
                    LintIssue::error(
                        id,
                        format!(
                            "the player ship '{object}' spawns in the cell {cell}, outside \
                             `extent`; the world would stream around it in empty space"
                        ),
                    )
                } else {
                    LintIssue::warn(
                        id,
                        format!(
                            "'{object}' stands in the cell {cell}, outside `extent`, in empty \
                             space"
                        ),
                    )
                });
            });
        }
    }
    issues
}

/// Lint `bundle`'s scenarios given the whole walked set (known sections
/// = base + the bundle's own + its declared dependencies'; known
/// scenarios = every id across `all` plus the bundle's own).
fn lint_bundle<'a>(
    bundle: &'a WalkedBundle,
    all: &[WalkedBundle],
) -> Vec<(String, Option<&'a str>, LintIssue)> {
    let bundles_by_id: HashMap<&str, &WalkedBundle> =
        all.iter().map(|b| (b.id.as_str(), b)).collect();
    let mut known_scenarios: HashSet<String> = all
        .iter()
        .flat_map(|b| b.scenarios.iter().map(|s| s.id.clone()))
        .collect();
    known_scenarios.extend(bundle.scenarios.iter().map(|s| s.id.clone()));
    // The same set with its configs: a campaign member must be a launchable
    // chapter, a lesson's practice target must be a range built for
    // practising, and the New Game start must take the session's seed. All
    // three checks read this one map.
    let scenarios_by_id: HashMap<String, &ScenarioConfig> = all
        .iter()
        .flat_map(|b| b.scenarios.iter())
        .chain(bundle.scenarios.iter())
        .map(|s| (s.id.clone(), s))
        .collect();
    let practice_ranges: HashSet<String> = scenarios_by_id
        .iter()
        .filter(|(_, scenario)| scenario.role.is_lesson())
        .map(|(id, _)| id.clone())
        .collect();
    // What may PROVE a lesson: a chapter or a range, never a menu backdrop.
    let launchable: HashSet<String> = scenarios_by_id
        .iter()
        .filter(|(_, scenario)| !scenario.role.is_backdrop())
        .map(|(id, _)| id.clone())
        .collect();
    let (known_sections, known_ships) = visible_designs(bundle, all);

    // Visible stations, the same overlay again.
    let stations_by_bundle: HashMap<&str, &[StationDesignPrototype]> = all
        .iter()
        .map(|b| (b.id.as_str(), b.stations.as_slice()))
        .collect();
    let mut visible_stations: Vec<&StationDesignPrototype> = stations_by_bundle
        .get(BASE_MOD_ID)
        .map(|s| s.iter().collect())
        .unwrap_or_default();
    for dep in &bundle.manifest.meta.dependencies {
        if let Some(dep_stations) = stations_by_bundle.get(dep.as_str()) {
            visible_stations.extend(dep_stations.iter());
        }
    }
    visible_stations.extend(bundle.stations.iter());
    let known_research = visible_research(bundle, all);
    // The sites a section recipe's full expansion is planned at, from the
    // stations and research this bundle sees.
    let craft_sites = nova_scenario::prelude::section_craft_sites(
        &known_research,
        visible_stations.iter().map(|station| &station.design),
    );
    let known_stations = KnownStationDesigns::from_configs(visible_stations, &known_research);

    // Visible items: the catalog the merge builds when this bundle loads with
    // what it depends on, a dependent's replacement winning.
    let known_items = GameItems::new(
        effective_bundles(bundle, all)
            .into_iter()
            .flat_map(|walked| walked.items.iter().cloned()),
    );
    // Visible recipes, the same overlay: what the merge publishes.
    let known_recipes = GameRecipes::new(
        effective_bundles(bundle, all)
            .into_iter()
            .flat_map(|walked| walked.recipes.iter().cloned()),
    );

    let known_styles = visible_catalog(bundle, all);

    let mut issues: Vec<_> = bundle
        .nova_errors
        .iter()
        .map(|(owner, file, message)| {
            (
                owner.clone(),
                Some(file.as_str()),
                LintIssue {
                    severity: LintSeverity::Error,
                    scenario: file.clone(),
                    message: message.clone(),
                },
            )
        })
        .chain(bundle.content_errors.iter().map(|(file, message)| {
            (
                bundle.id.clone(),
                Some(file.as_str()),
                LintIssue {
                    severity: LintSeverity::Error,
                    scenario: file.clone(),
                    message: message.clone(),
                },
            )
        }))
        .collect();
    let music = nova_scenario::prelude::GameMusicTracks::new(
        all.iter()
            .chain([bundle])
            .flat_map(|bundle| bundle.music_tracks.iter().cloned()),
    );
    for scenario in &bundle.scenarios {
        for issue in lint_scenario(
            scenario,
            &known_sections,
            &known_ships,
            &known_stations,
            &known_scenarios,
            &known_items,
            &known_styles,
            &bundle.asteroids,
        )
        .into_iter()
        .chain(lint_scenario_music(scenario, &music))
        {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("scenario", &scenario.id),
                issue,
            ));
        }
    }

    // Ship well-formedness: validate every hull THIS bundle ships, so a
    // disconnected or unresolvable ship is caught even when no scenario spawns
    // it. Same rule the section catalog follows below.
    for ship in &bundle.ships {
        for issue in lint_ship_design_config(ship, &known_sections, &known_items, ship.id.as_str())
        {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("ship", ship.id.as_str()),
                issue,
            ));
        }
    }
    // Station well-formedness, the same rule: every station THIS bundle
    // ships, whether or not a scenario spawns it.
    for station in &bundle.stations {
        for issue in lint_station_design(
            station.id.as_str(),
            &station.design,
            &known_sections,
            &known_items,
            &known_research,
            station.id.as_str(),
        ) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("station", station.id.as_str()),
                issue,
            ));
        }
    }

    // Palette role styles: every palette THIS bundle ships dresses each
    // generated ship role and its stations in a visible style.
    for palette in &bundle.palettes {
        let style = &palette.styles.station;
        if known_styles.get_style(style).is_none() {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("palette", palette.id.as_str()),
                LintIssue {
                    severity: LintSeverity::Error,
                    scenario: palette.id.to_string(),
                    message: format!(
                        "palette '{}' dresses stations in unknown style '{style}'",
                        palette.id
                    ),
                },
            ));
        }
        for role in ShipRoleType::ALL {
            let style = palette.styles.get(role);
            if known_styles.get_style(style).is_none() {
                issues.push((
                    bundle.id.clone(),
                    bundle.file_of("palette", palette.id.as_str()),
                    LintIssue {
                        severity: LintSeverity::Error,
                        scenario: palette.id.to_string(),
                        message: format!(
                            "palette '{}' dresses {} ships in unknown style '{style}'",
                            palette.id,
                            role.label()
                        ),
                    },
                ));
            }
        }
    }

    // Start role references: every role THIS bundle ships names a hull from
    // the visible ships and a kit that fits its hold.
    for role in &bundle.start_roles {
        for issue in lint_start_role(
            role,
            &known_ships,
            &known_sections,
            &known_items,
            &known_styles,
            &known_research,
            role.id.as_str(),
            |id| {
                std::iter::once(bundle)
                    .chain(all.iter().filter(|candidate| {
                        candidate.id == BASE_MOD_ID
                            || bundle.manifest.meta.dependencies.contains(&candidate.id)
                    }))
                    .any(|candidate| candidate.job_designs.iter().any(|job| &job.id == id))
            },
        ) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("start role", role.id.as_str()),
                issue,
            ));
        }
    }

    for design in &bundle.job_designs {
        for fault in design.faults(&known_items) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("job", design.id.as_str()),
                LintIssue::error(design.id.as_str(), fault),
            ));
        }
    }

    // Cargo tables: the faults the merge reports, against the items this
    // bundle sees with what it depends on.
    for profile in &bundle.cargo_tables {
        for message in nova_assets::items::cargo_faults(profile, &known_items) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("cargo", profile.id.as_str()),
                LintIssue {
                    severity: LintSeverity::Error,
                    scenario: profile.id.to_string(),
                    message,
                },
            ));
        }
    }

    // A bounded generated world must fit the streamed window: a sphere past
    // the active window's half edge would reach cells the generator never
    // streams, so the player could be "inside" the bounds and in empty space.
    for scenario in &bundle.scenarios {
        let ScenarioWorldType::Generated(GeneratedWorldConfig {
            bounds: Some(bounds),
            ..
        }) = &scenario.world
        else {
            continue;
        };
        if !(bounds.radius.0 > 0.0 && bounds.radius.0 <= OPEN_WORLD_BOUNDS_RADIUS_MAX.0) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("scenario", &scenario.id),
                LintIssue {
                    severity: LintSeverity::Error,
                    scenario: scenario.id.clone(),
                    message: format!(
                        "generated world bounds radius {} m is outside (0, {}] m, the active \
                         window's half edge",
                        bounds.radius.0, OPEN_WORLD_BOUNDS_RADIUS_MAX.0
                    ),
                },
            ));
        }
    }

    // A bounded generated world keeps what it authors inside its extent,
    // on the open world's cell edge.
    for scenario in &bundle.scenarios {
        for issue in extent_issues(scenario) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("scenario", &scenario.id),
                issue,
            ));
        }
    }

    // The New Game start is the one scenario that takes the seed the player
    // typed, so the base bundle must name a generated world with no fixed
    // seed. A void or fixed-seed start would leave the typed seed unused.
    // It is the open world, so it fills every cell.
    if bundle.id == BASE_MOD_ID {
        if let Some(start) = &bundle.manifest.new_game_scenario {
            let message = match scenarios_by_id.get(start) {
                None => Some(format!(
                    "base declares new_game_scenario '{start}', which no bundle provides"
                )),
                Some(scenario) if !scenario.world.needs_session() => Some(format!(
                    "base declares new_game_scenario '{start}', whose world is {:?}; New Game \
                     supplies the seed, so the start must declare `world: Generated((seed: \
                     None))`",
                    scenario.world
                )),
                Some(ScenarioConfig {
                    world: ScenarioWorldType::Generated(GeneratedWorldConfig { extent, .. }),
                    ..
                }) if *extent != WorldExtentType::Unbounded => Some(format!(
                    "base declares new_game_scenario '{start}', whose extent is {extent:?}; the \
                     New Game start is the open world, so it must declare `extent: Unbounded`"
                )),
                Some(_) => None,
            };
            if let Some(message) = message {
                issues.push((
                    bundle.id.clone(),
                    bundle.file_of("scenario", start),
                    LintIssue {
                        severity: LintSeverity::Error,
                        scenario: start.clone(),
                        message,
                    },
                ));
            }
        }
        // The first mission launches with no world setup, so its start must be a
        // scenario a player is sent into and must bring its own world.
        if let Some(start) = &bundle.manifest.training_scenario {
            let message = match scenarios_by_id.get(start) {
                None => Some(format!(
                    "base declares training_scenario '{start}', which no bundle provides"
                )),
                Some(scenario) if scenario.role.is_backdrop() => Some(format!(
                    "base declares training_scenario '{start}', which is a backdrop; the \
                     first mission must start a scenario a player flies"
                )),
                Some(scenario) if scenario.world.needs_session() => Some(format!(
                    "base declares training_scenario '{start}', whose world takes its seed \
                     from New Game; the first mission has no world setup to supply one"
                )),
                Some(_) => None,
            };
            if let Some(message) = message {
                issues.push((
                    bundle.id.clone(),
                    bundle.file_of("scenario", start),
                    LintIssue {
                        severity: LintSeverity::Error,
                        scenario: start.clone(),
                        message,
                    },
                ));
            }
        }
    }
    // Check the base pool and stock design against each bundle's compiled
    // asteroid catalog. A failed compile already has diagnostics.
    let base_rocks = bundles_by_id
        .get(BASE_MOD_ID)
        .and_then(|base| base.manifest.rock_designs.as_ref())
        .filter(|_| !bundle.asteroids.is_empty());
    if let Some(ids) = base_rocks {
        if let Err(faults) = bundle.asteroids.rock_designs(ids) {
            for message in faults {
                issues.push((
                    bundle.id.clone(),
                    None,
                    LintIssue {
                        severity: LintSeverity::Error,
                        scenario: bundle.id.clone(),
                        message: format!("base {message}"),
                    },
                ));
            }
        }
    }

    // Campaign membership: every scenario a campaign lists must resolve to a
    // known scenario (base + all bundles + this bundle's own), or the picker
    // renders a header row launching nothing.
    for campaign in &bundle.campaigns {
        for issue in lint_campaign(campaign, &scenarios_by_id) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("campaign", &campaign.id),
                issue,
            ));
        }
    }

    // Lesson well-formedness: required fields, the body cap, a loop grid that
    // can actually be cut into frames, and a practice target that both exists
    // and declares itself a range. Keyed by lesson id in the same channel the
    // scenario checks use, so a broken lesson is addressable by name.
    //
    // The orphan check runs over a DIFFERENT pair of sets: the ranges judged
    // are the ones this bundle ships, and the lessons that keep one reachable
    // are every lesson in the walked tree, because a mod's lesson may practise
    // in a base range. Judging base's ranges against a mod's own lessons would
    // report all of them as unreachable in every other bundle's report.
    let own_ranges: HashSet<String> = bundle
        .scenarios
        .iter()
        .filter(|s| s.role.is_lesson())
        .map(|s| s.id.clone())
        .collect();
    let all_lessons: Vec<&Lesson> = all.iter().flat_map(|b| b.lessons.iter()).collect();
    let findings = lint_lessons(
        bundle.lessons.iter(),
        &known_scenarios,
        &practice_ranges,
        &launchable,
        &nova_scenario::lint::is_message_key,
    );
    for (kind, findings) in [
        ("lesson", findings),
        ("scenario", unused_practice_ranges(all_lessons, &own_ranges)),
    ] {
        for issue in findings {
            let file = bundle.file_of(kind, &issue.lesson);
            issues.push((bundle.id.clone(), file, lesson_issue(issue)));
        }
    }

    // UI-theme well-formedness: a theme must RESOLVE - every role reachable
    // through its inheritance chain, every palette variable it names declared,
    // every hex parseable. The chain is walked against every theme visible to
    // this bundle (base + declared dependencies + its own), because a mod's
    // theme may inherit from a base one. A theme that does not resolve is not
    // a theme that looks wrong; it is one the game would refuse and fall back
    // from, so the player would never see it at all.
    let themes_by_bundle: HashMap<&str, &[UiThemeConfig]> = all
        .iter()
        .map(|b| (b.id.as_str(), b.ui_themes.as_slice()))
        .collect();
    let mut visible_themes: Vec<UiThemeConfig> = themes_by_bundle
        .get(BASE_MOD_ID)
        .map(|t| t.to_vec())
        .unwrap_or_default();
    for dep in &bundle.manifest.meta.dependencies {
        if let Some(dep_themes) = themes_by_bundle.get(dep.as_str()) {
            visible_themes.extend(dep_themes.iter().cloned());
        }
    }
    visible_themes.extend(bundle.ui_themes.iter().cloned());
    for theme in &bundle.ui_themes {
        for issue in lint_theme(theme, &visible_themes) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("ui theme", &theme.id),
                LintIssue {
                    severity: LintSeverity::Error,
                    scenario: theme.id.clone(),
                    message: issue.message,
                },
            ));
        }
    }

    // Section-config well-formedness (turret joint trees today): validate
    // every section THIS bundle ships, so a malformed turret in a base or
    // mod catalog is caught even when no scenario inlines it.
    for section in &bundle.sections {
        for issue in nova_scenario::prelude::lint_section_config(section, bundle.id.as_str()) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("section", &section.base.id),
                issue,
            ));
        }
        // A build recipe names parts, so it is judged against the catalog this
        // bundle sees, the same `known_items` the stations read.
        for issue in nova_scenario::prelude::lint_section_recipe(
            section,
            known_recipes.section_recipe(&section.base.id),
            &known_items,
            nova_gameplay::prelude::GameSalvageConsts::default()
                .0
                .default_strip_yield as f32,
            section.base.id.as_str(),
        ) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("section", &section.base.id),
                issue,
            ));
        }
        for issue in nova_scenario::prelude::lint_section_requirements(
            section,
            &known_recipes,
            &craft_sites,
            section.base.id.as_str(),
        ) {
            issues.push((
                bundle.id.clone(),
                bundle.file_of("section", &section.base.id),
                issue,
            ));
        }
    }

    // Resource-ref membership: every `self:/` ref in this bundle's content -
    // section OR scenario - must name a declared `resources` member of THIS
    // bundle, and every `dep:/<id>/` ref must target a DECLARED dependency and
    // name a declared resource of it. Same gate the portal generator and the
    // runtime merge apply, in the static domain (the deps' resources come from
    // the walked set `all`). Validated once over `bundle.content`, independent
    // of the scenario loop.
    let declared_deps: HashSet<String> =
        bundle.manifest.meta.dependencies.iter().cloned().collect();
    let mut dep_refs: HashMap<String, nova_assets::mod_refs::DepRef> = HashMap::new();
    // `base` is the implicit universal `dep://base` target: supply it from the
    // walked set so `dep://base/X` validates without a `meta.dependencies`
    // entry. (`base: None` - the static lint validates but never rewrites.)
    if let Some(base_bundle) = bundles_by_id.get(BASE_MOD_ID) {
        dep_refs.insert(
            BASE_MOD_ID.to_string(),
            nova_assets::mod_refs::DepRef {
                base: None,
                resources: Some(base_bundle.manifest.resources.as_slice()),
            },
        );
    }
    for dep_id in &bundle.manifest.meta.dependencies {
        if dep_id == BASE_MOD_ID {
            continue;
        }
        if let Some(dep_bundle) = bundles_by_id.get(dep_id.as_str()) {
            dep_refs.insert(
                dep_id.clone(),
                nova_assets::mod_refs::DepRef {
                    base: None,
                    resources: Some(dep_bundle.manifest.resources.as_slice()),
                },
            );
        }
    }
    let scope = nova_assets::mod_refs::RefScope {
        self_base: "",
        self_resources: &bundle.manifest.resources,
        declared_deps: &declared_deps,
        deps: &dep_refs,
    };
    for (file, item) in &bundle.content {
        let (kind, id) = item.identity();
        let scenario = id.to_owned();
        let (violations, bare_refs) = match item {
            LintAsset::Content(asset) => nova_assets::mod_refs::content_ref_findings(asset, &scope),
            LintAsset::Gameplay(asset) => asset.resource_ref_findings(&scope),
        };
        for message in violations {
            issues.push((
                bundle.id.clone(),
                Some(file.as_str()),
                LintIssue {
                    severity: LintSeverity::Error,
                    scenario: scenario.clone(),
                    message: format!("{kind} {message}"),
                },
            ));
        }
        // A style's greeble rules must compile: known ids, symmetric
        // connects, no hard ban on a forceable greeble, and every fixture a
        // greeble names listed by the style. The merge drops a style that
        // fails, so the fault is an error here.
        let style = match item {
            LintAsset::Content(asset) => match asset.as_ref() {
                ContentDeclarationType::Style(style) => Some(style),
                _ => None,
            },
            LintAsset::Gameplay(_) => None,
        };
        if let Some(style) = style {
            for fault in style.compile_greebles().err().into_iter().flatten() {
                issues.push((
                    bundle.id.clone(),
                    Some(file.as_str()),
                    LintIssue {
                        severity: LintSeverity::Error,
                        scenario: scenario.clone(),
                        message: format!("{kind} greeble rules: {fault}"),
                    },
                ));
            }
            for fault in fixture_tint_faults(bundle, all, style) {
                issues.push((
                    bundle.id.clone(),
                    Some(file.as_str()),
                    LintIssue {
                        severity: LintSeverity::Error,
                        scenario: scenario.clone(),
                        message: format!("{kind} {fault}"),
                    },
                ));
            }
        }
        let palette = match item {
            LintAsset::Gameplay(asset) => match asset.as_ref() {
                GameplayAssetType::Palette(palette) => Some(palette),
                _ => None,
            },
            LintAsset::Content(_) => None,
        };
        if let Some(palette) = palette {
            for fault in palette.faults() {
                issues.push((
                    bundle.id.clone(),
                    Some(file.as_str()),
                    LintIssue {
                        severity: LintSeverity::Error,
                        scenario: scenario.clone(),
                        message: format!("{kind} {fault}"),
                    },
                ));
            }
        }
        // Canonical enforcement: every asset ref must carry a scheme. A bare
        // (scheme-less) asset-path ref no longer resolves (base art lives under
        // assets/base), so it is an Error - caught here at author time rather
        // than as a runtime 404.
        for bare in bare_refs {
            issues.push((
                bundle.id.clone(),
                Some(file.as_str()),
                LintIssue {
                    severity: LintSeverity::Error,
                    scenario: scenario.clone(),
                    message: format!(
                        "{kind} references asset '{bare}' with no scheme - use \
                         'self://{bare}' for this mod's own art or 'dep://<id>/{bare}' for a \
                         dependency's (e.g. 'dep://base/{bare}' for a base-game asset)"
                    ),
                },
            ));
        }
    }
    for (resource, fault) in &bundle.sound_faults {
        issues.push((
            bundle.id.clone(),
            Some(resource.as_str()),
            LintIssue {
                severity: LintSeverity::Error,
                scenario: resource.clone(),
                message: format!("sound '{resource}' {fault}"),
            },
        ));
    }
    issues
}

/// One walked bundle's full content for the balance audit: the same walk as the
/// lint, with the parsed section CONFIGS (not just ids) so stats can join
/// through the dependency overlay.
pub struct AuditBundle {
    /// The bundle's id (directory-derived).
    pub id: String,
    /// The ids of bundles this one depends on.
    pub dependencies: Vec<String>,
    /// The bundle's parsed section configs.
    pub sections: Vec<SectionConfig>,
    /// The bundle's parsed ship configs.
    pub ships: Vec<ShipDesignPrototype>,
    /// The bundle's parsed scenario configs.
    pub scenarios: Vec<ScenarioConfig>,
    /// The balance findings this bundle DECLARES intended, read from its own
    /// [`BALANCE_ACKS_FILE`].
    pub acks: Vec<BalanceAck>,
}

/// Every bundle in the repo tree for the balance audit, base first.
pub fn audit_bundles() -> Vec<AuditBundle> {
    let mut all = walk_repo_bundles();
    project_nova_bundles(&mut all);
    all.into_iter()
        .map(|bundle| AuditBundle {
            dependencies: bundle.manifest.meta.dependencies.clone(),
            sections: bundle.sections,
            ships: bundle.ships,
            scenarios: bundle.scenarios,
            acks: bundle.acks,
            id: bundle.id,
        })
        .collect()
}

/// Every declared ack in the repo tree, paired with the bundle that declares
/// it - the [`partition_findings`](crate::balance::partition_findings) input
/// matching [`crate::balance::audit_content_tree`]'s findings.
pub fn tree_acks() -> Vec<(String, BalanceAck)> {
    audit_bundles()
        .into_iter()
        .flat_map(|bundle| {
            let id = bundle.id;
            bundle.acks.into_iter().map(move |ack| (id.clone(), ack))
        })
        .collect()
}

/// Walk the whole repo content tree and lint every scenario. Returns
/// `(bundle id, issue)` pairs in a stable order.
pub fn lint_content_tree() -> Vec<(String, LintIssue)> {
    let mut bundles = walk_repo_bundles();
    project_nova_bundles(&mut bundles);
    let mut issues = Vec::new();
    for bundle in &bundles {
        issues.extend(
            lint_bundle(bundle, &bundles)
                .into_iter()
                .map(|(owner, _, issue)| (owner, issue)),
        );
    }
    issues
}

/// Resolve a `--target` argument to a mod directory: an existing
/// directory path wins (an external modder's work-in-progress lives
/// anywhere); otherwise an in-repo id under `webmods/<id>` or
/// `assets/mods/<id>`, with `base` -> `assets/base`.
pub fn resolve_target(arg: &str) -> Option<PathBuf> {
    let direct = PathBuf::from(arg);
    if direct.is_dir() {
        return Some(direct);
    }
    let root = workspace_root();
    if arg == BASE_MOD_ID {
        return Some(root.join("assets/base"));
    }
    for parent in ["webmods", "assets/mods"] {
        let candidate = root.join(parent).join(arg);
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

/// Lint ONE mod (the `--target` mode): the target's scenarios only, but with
/// the FULL repo walk as the known set - chains into base or dependency
/// scenarios resolve, and an external mod (a path outside the repo) still sees
/// the base catalog. The target's dir name is its id (the portal rule); an
/// in-repo target is deduped from the walked set by that id.
pub fn lint_target(dir: &Path) -> Vec<(String, LintIssue)> {
    let id = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "target".to_string());
    let target = read_bundle(&id, dir);
    let mut repo: Vec<WalkedBundle> = walk_repo_bundles()
        .into_iter()
        .filter(|b| b.id != target.id)
        .collect();
    repo.push(target);
    project_nova_bundles(&mut repo);
    lint_bundle(repo.last().expect("target was pushed"), &repo)
        .into_iter()
        .map(|(owner, _, issue)| (owner, issue))
        .collect()
}

/// The effective section catalog of the repo bundles `ids` as ship-part
/// snapshot packs: each bundle, base and every bundle it depends on, once
/// each, in id order. The content lint builds its generated-ship snapshot from
/// the same packs, so a caller hashes and draws from what the lint checked.
///
/// # Panics
///
/// If the repo tree holds no bundle with one of the ids.
pub fn repo_ship_part_packs(ids: &[&str]) -> Vec<ShipPartPack> {
    let mut all = walk_repo_bundles();
    project_nova_bundles(&mut all);
    let mut packs = BTreeMap::new();
    for id in ids {
        let bundle = all
            .iter()
            .find(|bundle| bundle.id == *id)
            .unwrap_or_else(|| panic!("the repo tree holds no bundle '{id}'"));
        for pack in ship_part_packs(bundle, &all) {
            packs.entry(pack.id.clone()).or_insert(pack);
        }
    }
    packs.into_values().collect()
}

/// The research tree the merge builds from the repo bundles `ids`, base and
/// every bundle each depends on, in load order; the tree
/// [`repo_ship_part_packs`]'s snapshot generates sets from.
///
/// # Panics
///
/// If the repo tree holds no bundle with one of the ids.
pub fn repo_research_tree(ids: &[&str]) -> GameResearchTree {
    let mut all = walk_repo_bundles();
    project_nova_bundles(&mut all);
    let mut nodes: Vec<ResearchNodeDesign> = Vec::new();
    let mut loaded: BTreeSet<&str> = BTreeSet::new();
    for id in ids {
        let bundle = all
            .iter()
            .find(|bundle| bundle.id == *id)
            .unwrap_or_else(|| panic!("the repo tree holds no bundle '{id}'"));
        for walked in effective_bundles(bundle, &all) {
            if !loaded.insert(walked.id.as_str()) {
                continue;
            }
            for node in &walked.research_nodes {
                match nodes.iter_mut().find(|kept| kept.id == node.id) {
                    Some(kept) => *kept = node.clone(),
                    None => nodes.push(node.clone()),
                }
            }
        }
    }
    GameResearchTree::new(nodes)
}

/// The bundles whose content loads with `bundle`: base, every bundle it
/// depends on directly or through another, and itself, each after every
/// bundle it depends on, so a later item or section replaces an earlier one
/// as the merge does. One walk for items and ship parts, so the two lints
/// cannot disagree on a mod chain. A dependency missing from the walk is left
/// out; a chain deeper than the mod format walks keeps only base and the
/// bundle, and [`item_pack_faults`] names it.
fn effective_bundles<'a>(bundle: &WalkedBundle, all: &'a [WalkedBundle]) -> Vec<&'a WalkedBundle> {
    let graph: DepGraph = all
        .iter()
        .map(|walked| (walked.id.clone(), walked.manifest.meta.dependencies.clone()))
        .collect();
    let reach = |id: &str| -> BTreeSet<String> {
        let mut deps: BTreeSet<String> = transitive_deps(&graph, id)
            .unwrap_or_default()
            .into_iter()
            .collect();
        if id != BASE_MOD_ID {
            deps.insert(BASE_MOD_ID.to_string());
        }
        deps
    };
    let deps = reach(&bundle.id);
    let mut bundles: Vec<&WalkedBundle> = all
        .iter()
        .filter(|walked| walked.id == bundle.id || deps.contains(&walked.id))
        .collect();
    // A bundle reaches strictly more than any bundle it depends on.
    bundles.sort_by_cached_key(|walked| reach(&walked.id).len());
    bundles
}

/// `bundle`'s effective section catalog as snapshot packs: one per bundle of
/// [`effective_bundles`], each naming its declared dependencies and `base`,
/// every mod's implicit dependency, so a dependency missing from the walk is
/// left for the snapshot to name.
/// The styles and palettes visible to `bundle`, each overlaid last-wins by id
/// like the merge overlays them: a dependent's restyle of a base id replaces
/// it in place rather than shadowing a duplicate.
fn visible_catalog(bundle: &WalkedBundle, all: &[WalkedBundle]) -> GameStyles {
    let mut styles: Vec<ShipStyleConfig> = Vec::new();
    let mut palettes: Vec<FactionPaletteConfig> = Vec::new();
    for walked in effective_bundles(bundle, all) {
        for style in &walked.styles {
            match styles.iter_mut().find(|s| s.id == style.id) {
                Some(existing) => *existing = style.clone(),
                None => styles.push(style.clone()),
            }
        }
        for palette in &walked.palettes {
            match palettes.iter_mut().find(|p| p.id == palette.id) {
                Some(existing) => *existing = palette.clone(),
                None => palettes.push(palette.clone()),
            }
        }
    }
    GameStyles::new(styles, palettes)
}

/// The research tree the merge builds when `bundle` loads with what it
/// depends on: nodes in the order each id first loads, a dependent's
/// override in the place of the node it replaces.
fn visible_research(bundle: &WalkedBundle, all: &[WalkedBundle]) -> GameResearchTree {
    let mut nodes: Vec<ResearchNodeDesign> = Vec::new();
    for walked in effective_bundles(bundle, all) {
        for node in &walked.research_nodes {
            match nodes.iter_mut().find(|kept| kept.id == node.id) {
                Some(kept) => *kept = node.clone(),
                None => nodes.push(node.clone()),
            }
        }
    }
    GameResearchTree::new(nodes)
}

/// Whether the glTF binary `bytes` has a material whose base colour is the
/// greeble key magenta, the slot a tinted fixture's hull finish replaces.
fn glb_carries_key(bytes: &[u8]) -> Result<bool, String> {
    let word = |at: usize| -> Result<u32, String> {
        let slice = bytes
            .get(at..at + 4)
            .ok_or_else(|| "is shorter than a glTF binary header".to_string())?;
        Ok(u32::from_le_bytes(slice.try_into().expect("four bytes")))
    };
    if bytes.get(0..4) != Some(b"glTF") || word(16)? != u32::from_le_bytes(*b"JSON") {
        return Err("is not a glTF binary with a JSON chunk".to_string());
    }
    let length = word(12)? as usize;
    let chunk = bytes
        .get(20..20 + length)
        .ok_or_else(|| "has a JSON chunk past its end".to_string())?;
    let json: serde_json::Value =
        serde_json::from_slice(chunk).map_err(|error| format!("has bad JSON: {error}"))?;
    let key = [1.0, 0.0, 1.0];
    Ok(json["materials"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|material| material["pbrMetallicRoughness"]["baseColorFactor"].as_array())
        .any(|factor| {
            factor.len() >= 3
                && key
                    .iter()
                    .zip(factor)
                    .all(|(want, got)| got.as_f64().is_some_and(|got| (got - want).abs() < 1e-3))
        }))
}

/// The file on disk a fixture model ref names, seen from `bundle`: a
/// `self://` path under its root, a `dep://<id>/` path under that bundle's.
/// `None` for a ref the walk cannot place; the reference checks report it.
fn fixture_model_file(bundle: &WalkedBundle, all: &[WalkedBundle], path: &str) -> Option<PathBuf> {
    let path = path.split('#').next()?;
    if let Some(rest) = path.strip_prefix("self://") {
        return Some(bundle.dir.join(rest));
    }
    let rest = path.strip_prefix("dep://")?;
    let (id, rest) = rest.split_once('/')?;
    let owner = all
        .iter()
        .chain(std::iter::once(bundle))
        .find(|walked| walked.id == id)?;
    Some(owner.dir.join(rest))
}

/// Every fixture of `style` whose model's key slots and `tint` disagree: a
/// keyed model with no tint source renders magenta, and a hull tint on a
/// model with no key slot tints nothing.
fn fixture_tint_faults(
    bundle: &WalkedBundle,
    all: &[WalkedBundle],
    style: &ShipStyleConfig,
) -> Vec<String> {
    let mut faults = Vec::new();
    for fixture in &style.fixtures {
        let Some(file) = fixture
            .model
            .path()
            .and_then(|path| fixture_model_file(bundle, all, path))
        else {
            continue;
        };
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        match (glb_carries_key(&bytes), fixture.tint) {
            (Err(error), _) => faults.push(format!(
                "fixture '{}': model {} {error}",
                fixture.id,
                file.display()
            )),
            (Ok(true), DecorTintType::Baked) => faults.push(format!(
                "fixture '{}' carries the key magenta but its tint is Baked: it would render \
                 magenta; set tint: Hull",
                fixture.id
            )),
            (Ok(false), DecorTintType::Hull) => faults.push(format!(
                "fixture '{}' has tint: Hull but its model has no key magenta material to tint",
                fixture.id
            )),
            (Ok(_), _) => {}
        }
    }
    faults
}

fn ship_part_packs(bundle: &WalkedBundle, all: &[WalkedBundle]) -> Vec<ShipPartPack> {
    effective_bundles(bundle, all)
        .into_iter()
        .map(|walked| {
            let mut dependencies: BTreeSet<String> =
                walked.manifest.meta.dependencies.iter().cloned().collect();
            if walked.id != BASE_MOD_ID {
                dependencies.insert(BASE_MOD_ID.to_string());
            }
            ShipPartPack {
                id: walked.id.clone(),
                dependencies: dependencies.into_iter().collect(),
                sections: walked.sections.clone(),
            }
        })
        .collect()
}

/// The class of design section `section_id` of `ship`, or `None` when the
/// design or the section does not resolve (an error where the design is
/// linted).
fn section_class(
    ship: &SpaceshipConfig,
    section_id: &str,
    sections: &KnownSections,
    ships: &KnownShipDesigns,
) -> Option<SectionClass> {
    let design = match &ship.design {
        ShipDesignSource::Inline(design) => design,
        ShipDesignSource::Prototype { id, .. } => ships.get(id)?,
    };
    let placed = design
        .sections
        .iter()
        .find(|placed| placed.id == section_id)?;
    Some(match &placed.source {
        SectionSource::Inline(config) => config.kind.class(),
        SectionSource::Prototype { id, .. } => sections.get(id)?.kind.class(),
    })
}

/// The reserved-source input overlaps in one scenario: every player
/// `input_mapping` binding whose physical source the always-on flight or
/// camera rig already reserves (`consume_input: false`, so both fire).
/// Returns `(section id, colliding source, the verb it drives)` - the raw
/// material for an `input-overlap` finding. See
/// `nova_ship::flight_rig_reserved_sources` and lesson
/// `input-mapping-overlays-flight-rig`.
///
/// A binding that matches a `nova_ship::shared_section_sources` row by
/// section class and source is not an overlap: that row names the rule that
/// keeps the two holders apart. A section whose class does not resolve gets no
/// such exemption.
///
/// Through [`EventActionConfig::walk`]: the rigs reserve their sources
/// whenever the player's ship exists, so a player staged from inside a
/// `Sequence` or `Cinematic` beat carries the same overlap as one a handler
/// places itself.
fn scenario_input_overlaps(
    scenario: &ScenarioConfig,
    sections: &KnownSections,
    ships: &KnownShipDesigns,
) -> Vec<(String, InputSource, String)> {
    let reserved: HashMap<InputSource, &'static str> =
        flight_rig_reserved_sources().into_iter().collect();
    let shared = shared_section_sources();
    let mut out = Vec::new();
    for action in scenario.events.iter().flat_map(|event| &event.actions) {
        action.walk(&mut |action| {
            let EventActionConfig::SpawnScenarioObject(config) = action else {
                return;
            };
            let ScenarioObjectKind::Spaceship(ship) = &config.kind else {
                return;
            };
            let SpaceshipController::Player(player) = &ship.controller else {
                return;
            };
            // `input_mapping` is ordered, so the findings - and the report
            // file the CI diff compares - come out the same every run.
            for (section_id, bindings) in &player.input_mapping {
                let class = section_class(ship, section_id, sections, ships);
                for source in bindings {
                    let Some(verb) = reserved.get(source) else {
                        continue;
                    };
                    if shared
                        .iter()
                        .any(|row| Some(row.class) == class && row.source == *source)
                    {
                        continue;
                    }
                    out.push((section_id.clone(), *source, (*verb).to_string()));
                }
            }
        });
    }
    out
}

/// The injection actions one scenario's script runs, sorted and deduplicated.
///
/// Empty means the scenario only does bookkeeping: objectives, variables,
/// dialogue and camera. Non-empty makes it a creative map. Computed here and
/// never authored, so a scenario cannot declare itself clean.
fn scenario_injections(scenario: &ScenarioConfig) -> Vec<String> {
    let mut names: BTreeSet<&'static str> = BTreeSet::new();
    for event in &scenario.events {
        for action in &event.actions {
            action.collect_injections(&mut names);
        }
    }
    names.into_iter().map(str::to_string).collect()
}

fn lint_severity(severity: LintSeverity) -> ReportSeverity {
    match severity {
        LintSeverity::Error => ReportSeverity::Error,
        LintSeverity::Warn => ReportSeverity::Warn,
    }
}

/// Build the unified [`ContentReport`] over an already-walked bundle set,
/// reporting on the bundles named in `report_ids`. Runs all three checker
/// families in one pass and attaches each finding's source file from the
/// walk's provenance. `collect_tree` and `collect_target` are the two
/// entry points; the split of `all` vs `report_ids` is what lets a
/// `--target` lint see the whole repo for context while reporting only the
/// target's own findings.
fn build_report(
    all: &[WalkedBundle],
    report_ids: &HashSet<String>,
    target: Option<String>,
) -> ContentReport {
    let by_id: HashMap<&str, &WalkedBundle> = all.iter().map(|b| (b.id.as_str(), b)).collect();
    let file_of = |bundle: &str, kind: &str, element: &str| -> Option<String> {
        by_id
            .get(bundle)
            .and_then(|b| b.file_of(kind, element))
            .map(str::to_string)
    };

    let mut findings = Vec::new();

    // 1. Reference / geometry / resource checks (nova_scenario::lint).
    for bundle in all.iter().filter(|b| report_ids.contains(&b.id)) {
        for (bundle_id, file, issue) in lint_bundle(bundle, all) {
            findings.push(Finding {
                bundle: bundle_id,
                file: file.map(str::to_owned),
                severity: lint_severity(issue.severity),
                category: Category::Reference,
                element: issue.scenario,
                message: issue.message,
                suggestion: None,
            });
        }
    }

    // 1b. Generated-ship parts: each reported bundle's effective catalog, base
    // and its transitive dependencies included, must build one snapshot. A
    // fault that names a pack is reported against that pack, reported or not,
    // so a `--target` lint names base for a base stat. An unordered duplicate
    // goes to the first of its two packs a report covers. A missing family
    // belongs to base when base's own catalog misses it too, else to the
    // catalog that raises it. Each fault is reported once per owner, so two
    // mods that each lose the same family are both named.
    let base_id = BASE_MOD_ID.to_string();
    let base_ship_part_faults = by_id
        .get(BASE_MOD_ID)
        .and_then(|base| {
            ShipPartSnapshot::build(
                &ship_part_packs(base, all),
                &visible_catalog(base, all).palettes,
                &visible_research(base, all),
                &GameRecipes::new(
                    effective_bundles(base, all)
                        .into_iter()
                        .flat_map(|bundle| bundle.recipes.iter().cloned()),
                ),
            )
            .err()
        })
        .unwrap_or_default();
    let mut ship_part_faults: BTreeSet<(String, &str, String, String)> = BTreeSet::new();
    for bundle in all.iter().filter(|b| report_ids.contains(&b.id)) {
        let Err(faults) = ShipPartSnapshot::build(
            &ship_part_packs(bundle, all),
            &visible_catalog(bundle, all).palettes,
            &visible_research(bundle, all),
            &GameRecipes::new(
                effective_bundles(bundle, all)
                    .into_iter()
                    .flat_map(|bundle| bundle.recipes.iter().cloned()),
            ),
        ) else {
            continue;
        };
        for fault in faults {
            let (owner, kind, element) = match &fault {
                ShipPartFault::InvalidStat { pack, id, .. }
                | ShipPartFault::DuplicateInPack { pack, id }
                | ShipPartFault::UnlanedExit { pack, id, .. } => (pack, "section", id.as_str()),
                ShipPartFault::DuplicatePack { pack }
                | ShipPartFault::UnknownDependency { pack, .. } => (pack, "", "ship parts"),
                ShipPartFault::UnorderedDuplicate { id, first, second } => {
                    let owner = if !report_ids.contains(first) && report_ids.contains(second) {
                        second
                    } else {
                        first
                    };
                    (owner, "section", id.as_str())
                }
                ShipPartFault::MissingFamily(_) | ShipPartFault::MissingUniversalTurret
                    if base_ship_part_faults.contains(&fault) =>
                {
                    (&base_id, "", "ship parts")
                }
                ShipPartFault::MissingFamily(_) | ShipPartFault::MissingUniversalTurret => {
                    (&bundle.id, "", "ship parts")
                }
                ShipPartFault::TooFewPalettes { .. } if base_ship_part_faults.contains(&fault) => {
                    (&base_id, "", "palettes")
                }
                ShipPartFault::TooFewPalettes { .. } => (&bundle.id, "", "palettes"),
                ShipPartFault::InvalidResearch(id) => (&bundle.id, "research node", id.as_str()),
                ShipPartFault::MissingRoleStyle { .. }
                | ShipPartFault::MissingPaletteStationStyle { .. }
                | ShipPartFault::MissingStationPart { .. } => {
                    unreachable!(
                        "only arming the open world checks styles and station parts, not a \
                         snapshot"
                    )
                }
            };
            ship_part_faults.insert((owner.clone(), kind, element.to_string(), fault.to_string()));
        }
    }
    for (bundle, kind, element, message) in ship_part_faults {
        findings.push(Finding {
            file: file_of(&bundle, kind, &element),
            bundle,
            severity: ReportSeverity::Error,
            category: Category::Reference,
            element,
            message,
            suggestion: None,
        });
    }

    // 1c. Items, recipes, research packs, encounters and the ammo floor of recipes:
    // the rule the merge applies, over every walked pack at once, since a player may enable any of them together and the
    // merge then refuses both packs of an unrelated duplicate, or the mod
    // that cheapens a base recipe input. A fault is reported against
    // the pack the rule refuses, when a reported bundle loads that pack.
    // This is stricter than the merge, which sees only the enabled packs: two
    // repo packs that are never enabled together still fail here, and a
    // `--target` mod is checked against every repo pack. A check of each
    // bundle's own dependency set would never report an unrelated duplicate.
    let loaded: HashSet<&str> = all
        .iter()
        .filter(|b| report_ids.contains(&b.id))
        .flat_map(|bundle| effective_bundles(bundle, all))
        .map(|walked| walked.id.as_str())
        .collect();
    let packs: Vec<ItemPack> = all
        .iter()
        .map(|walked| ItemPack {
            id: walked.id.as_str(),
            dependencies: walked.manifest.meta.dependencies.as_slice(),
            items: walked.items.iter().collect(),
            recipes: walked.recipes.iter().collect(),
            research_nodes: walked.research_nodes.iter().collect(),
            encounters: walked.encounters.iter().collect(),
            music_tracks: walked.music_tracks.iter().collect(),
            sections: walked.sections.iter().collect(),
        })
        .collect();
    let item_faults: Vec<(String, String)> = item_pack_faults(&packs)
        .into_iter()
        .filter(|(pack, _)| loaded.contains(pack.as_str()))
        .flat_map(|(pack, messages)| {
            messages
                .into_iter()
                .map(move |message| (pack.clone(), message))
        })
        .collect();
    for (bundle, message) in item_faults {
        findings.push(Finding {
            file: None,
            bundle,
            severity: ReportSeverity::Error,
            category: Category::Reference,
            element: "items".to_string(),
            message,
            suggestion: None,
        });
    }

    // 2. Balance / fairness audit (nova_authoring::balance), acks applied.
    let audit_bundles: Vec<AuditBundle> = all
        .iter()
        .map(|b| AuditBundle {
            id: b.id.clone(),
            dependencies: b.manifest.meta.dependencies.clone(),
            sections: b.sections.clone(),
            ships: b.ships.clone(),
            scenarios: b.scenarios.clone(),
            acks: b.acks.clone(),
        })
        .collect();
    let audits = crate::balance::audit_bundles_to_audits(&audit_bundles);
    let scenarios_audited = audits
        .iter()
        .filter(|(bundle, _)| report_ids.contains(bundle))
        .count();
    let balance_findings: Vec<(String, crate::balance::BalanceFinding)> = audits
        .iter()
        .filter(|(bundle, _)| report_ids.contains(bundle))
        .flat_map(|(bundle, audit)| {
            audit
                .findings()
                .into_iter()
                .map(move |finding| (bundle.clone(), finding))
        })
        .collect();
    // Only acks in the reported scope: a whole-tree lint prunes every ack,
    // a --target lint only the target's, so another mod's ack is not
    // falsely stale against a single-mod walk.
    let acks: Vec<(String, BalanceAck)> = all
        .iter()
        .filter(|b| report_ids.contains(&b.id))
        .flat_map(|b| b.acks.iter().map(|ack| (b.id.clone(), ack.clone())))
        .collect();
    let (active, acked, stale) = crate::balance::partition_findings(balance_findings, &acks);
    for (bundle, finding) in active {
        let file = file_of(&bundle, "scenario", &finding.scenario);
        let suggestion = match finding.kind {
            crate::balance::FindingKind::SpawnedDead => Some(format!(
                "spawn '{}' outside its threat envelope, or delay it past OnStart so the \
                 player has fired before it opens up",
                finding.hostile
            )),
            crate::balance::FindingKind::CloseSpawn => Some(format!(
                "distance or delay '{}', or record it in this mod's {BALANCE_ACKS_FILE} if \
                 the close reinforcement is intended",
                finding.hostile
            )),
        };
        findings.push(Finding {
            bundle: bundle.clone(),
            file,
            severity: match finding.severity {
                crate::balance::BalanceSeverity::Error => ReportSeverity::Error,
                crate::balance::BalanceSeverity::Warn => ReportSeverity::Warn,
            },
            category: Category::Balance,
            element: format!("{} > {}", finding.scenario, finding.hostile),
            message: finding.message,
            suggestion,
        });
    }
    // A stale ack fails the build (it names an exception the content moved
    // past), so it is an Error-grade finding here - the exit code keys on
    // error count and this preserves the "non-zero on stale ack" rule.
    for (bundle, ack) in stale {
        findings.push(Finding {
            bundle: bundle.to_string(),
            file: file_of(bundle, "scenario", &ack.scenario),
            severity: ReportSeverity::Error,
            category: Category::Balance,
            element: format!("{} > {}", ack.scenario, ack.hostile),
            message: format!(
                "stale ack ({}): task {} acknowledged a {} finding for '{}' that no live \
                 audit raises - the content was rebalanced; prune it from the mod's \
                 {BALANCE_ACKS_FILE}",
                ack.kind, ack.task, ack.kind, ack.hostile
            ),
            suggestion: Some(format!("remove the dead entry from {BALANCE_ACKS_FILE}")),
        });
    }
    let acked_findings: Vec<AckedFinding> = acked
        .into_iter()
        .map(|(bundle, finding, ack)| AckedFinding {
            file: file_of(&bundle, "scenario", &finding.scenario),
            element: format!("{} > {}", finding.scenario, finding.hostile),
            message: finding.message,
            ack_task: ack.task.clone(),
            ack_reason: ack.reason.clone(),
            bundle,
        })
        .collect();

    // 3. Reserved-source input-overlap check.
    for bundle in all.iter().filter(|b| report_ids.contains(&b.id)) {
        let (sections, ships) = visible_designs(bundle, all);
        for scenario in &bundle.scenarios {
            for (section_id, source, verb) in scenario_input_overlaps(scenario, &sections, &ships) {
                let key = source.label();
                findings.push(Finding {
                    bundle: bundle.id.clone(),
                    file: file_of(&bundle.id, "scenario", &scenario.id),
                    severity: ReportSeverity::Error,
                    category: Category::InputOverlap,
                    element: format!("{} > {}", scenario.id, section_id),
                    message: format!(
                        "section '{section_id}' binds {key}, which the flight rig already \
                         drives ({verb}, consume_input: false) - one press drives both"
                    ),
                    suggestion: Some(format!(
                        "rebind '{section_id}' off {key}; a turret takes LMB and the analog \
                         RightTrigger2, and each section kind's default sources are free"
                    )),
                });
            }
        }
    }

    // 4. Creative-map classification. Context, not a finding: the report says
    // which scenarios reach into the world, and grades none of them.
    let mut creative_maps = Vec::new();
    for bundle in all.iter().filter(|b| report_ids.contains(&b.id)) {
        for scenario in &bundle.scenarios {
            let actions = scenario_injections(scenario);
            if actions.is_empty() {
                continue;
            }
            creative_maps.push(CreativeMap {
                bundle: bundle.id.clone(),
                file: file_of(&bundle.id, "scenario", &scenario.id),
                scenario: scenario.id.clone(),
                actions,
            });
        }
    }

    // A finding may name a bundle outside the report, such as a base
    // ship-part fault under `--target`; the report groups by this list.
    let bundles: Vec<String> = all
        .iter()
        .map(|b| b.id.clone())
        .filter(|id| report_ids.contains(id) || findings.iter().any(|f| &f.bundle == id))
        .collect();

    ContentReport {
        target,
        bundles,
        scenarios_audited,
        findings,
        acked: acked_findings,
        creative_maps,
    }
}

/// The unified content report over the whole repo tree: reference/geometry,
/// balance/fairness, and input-overlap findings for every bundle, each
/// located to its source file. This is what `content lint` (no `--target`)
/// produces.
pub fn collect_tree() -> ContentReport {
    let mut all = walk_repo_bundles();
    project_nova_bundles(&mut all);
    let report_ids: HashSet<String> = all.iter().map(|b| b.id.clone()).collect();
    build_report(&all, &report_ids, None)
}

/// The unified content report for ONE mod (`--target`): the same three
/// checker families over just the target's content, but with the full repo
/// walk as context so cross-mod chains, dependency sections and base
/// prototypes still resolve. The target's dir name is its id; an in-repo
/// target is deduped from the walked set by that id.
pub fn collect_target(dir: &Path) -> ContentReport {
    let id = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "target".to_string());
    let target = read_bundle(&id, dir);
    let target_id = target.id.clone();
    let mut all: Vec<WalkedBundle> = walk_repo_bundles()
        .into_iter()
        .filter(|b| b.id != target_id)
        .collect();
    all.push(target);
    project_nova_bundles(&mut all);
    let report_ids: HashSet<String> = std::iter::once(target_id.clone()).collect();
    build_report(&all, &report_ids, Some(target_id))
}

#[cfg(test)]
mod tests {
    use nova_assets::draft::prelude::AssetDraft;
    use nova_events::prelude::{Meters, Meters3, SectorCoord, WorldExtentType};
    use nova_gameplay::prelude::{AssetRef, ItemCategoryType, ItemDesign, ItemDesignId};
    use nova_mod_format::{BundleManifest, ModMeta};
    use nova_scenario::prelude::{
        GeneratedWorldConfig, InterfaceFeatureType, KnownSections, KnownShipDesigns, LintSeverity,
        ScenarioBoundsConfig, ScenarioConfig, ScenarioWorldType,
    };
    use nova_world_base::prelude::{
        ShipPartFamilyType, ShipPartFault, OPEN_WORLD_BOUNDS_RADIUS_MAX,
    };

    use super::{
        build_report, extent_issues, lint_bundle, scenario_input_overlaps, GameplayAssetType,
        KnownAsteroidDesigns, LintAsset, ReportSeverity, WalkedBundle,
    };
    use crate::base_content::{items::item_catalog, recipes::recipe_catalog};

    fn nova_bundle(
        id: &str,
        deps: &[&str],
        files: &[(&str, &str)],
    ) -> (tempfile::TempDir, WalkedBundle) {
        let dir = tempfile::tempdir().unwrap();
        let manifest = BundleManifest {
            content: files.iter().map(|(name, _)| (*name).into()).collect(),
            resources: vec![],
            meta: ModMeta {
                dependencies: deps.iter().map(|dep| (*dep).into()).collect(),
                ..Default::default()
            },
            new_game_scenario: None,
            training_scenario: None,
            rock_designs: None,
        };
        std::fs::write(
            dir.path().join("test.bundle.nova"),
            nova_mod_format::write_bundle(&manifest).unwrap(),
        )
        .unwrap();
        for (name, source) in files {
            std::fs::write(dir.path().join(name), source).unwrap();
        }
        let bundle = super::read_bundle(id, dir.path());
        (dir, bundle)
    }

    #[test]
    fn nova_consumable_and_diagnostics_point_to_the_handler_file() {
        let item = r#"item demo/kit { name = "Kit", description = "Repair kit", category = material, mass_g = 100, target_price_cr = 10 }"#;
        let handler = r#"world {
  on OnItemUsed {
    filter item(id = demo/kit)
    repair_section(target = most_damaged, amount = 40)
  }
}"#;
        let (_dir, bundle) = nova_bundle(
            "demo",
            &[],
            &[("items.nova", item), ("handlers.nova", handler)],
        );
        let mut bundles = [bundle];
        super::project_nova_bundles(&mut bundles);
        assert!(
            bundles[0].nova_errors.is_empty(),
            "{:?}",
            bundles[0].nova_errors
        );
        for (invalid, diagnostic) in [
            (
                handler.replace("demo/kit", "demo/missing"),
                "2:3: ERR[unknown_item]",
            ),
            (
                format!("{handler}\n{handler}"),
                "8:3: ERR[duplicate_item_use]: the consumable 'demo/kit' is defined more than once",
            ),
        ] {
            let (_dir, bundle) = nova_bundle(
                "demo",
                &[],
                &[("items.nova", item), ("handlers.nova", &invalid)],
            );
            let mut bundles = [bundle];
            super::project_nova_bundles(&mut bundles);
            let issues = lint_bundle(&bundles[0], &bundles);
            let [(owner, file, issue)] = issues.as_slice() else {
                panic!("expected one handler diagnostic: {issues:?}");
            };
            assert_eq!(owner, "demo");
            assert_eq!(*file, Some("handlers.nova"));
            assert_eq!(issue.scenario, "handlers.nova");
            assert!(
                issue
                    .message
                    .contains(&format!("demo/handlers.nova:{diagnostic}")),
                "{}",
                issue.message
            );
        }
    }

    #[test]
    fn nova_overrides_and_diagnostics_point_to_the_dependent_file() {
        let item = r#"item dep/kit { name = "Kit", description = "Repair kit", category = material, mass_g = 100, target_price_cr = 10 }"#;
        let repair = "hull_repair * { item = dep/kit, health = 20, duration = 1s }";
        let (dep_dir, dep) =
            nova_bundle("dep", &[], &[("items.nova", item), ("repair.nova", repair)]);
        let replacement = item.replace("100", "200");
        let (_target, target) = nova_bundle(
            "target",
            &["dep"],
            &[("skip.nova", ""), ("replacement.nova", &replacement)],
        );
        let mut bundles = [target, dep];
        super::project_nova_bundles(&mut bundles);
        assert!(
            bundles[0].nova_errors.is_empty(),
            "{:?}",
            bundles[0].nova_errors
        );
        assert!(bundles[0].content.iter().any(|(file, item)| file == "replacement.nova"
            && matches!(item, LintAsset::Gameplay(asset) if matches!(asset.as_ref(), GameplayAssetType::Item(kit) if kit.id.as_str() == "dep/kit" && kit.mass_g == 200))));

        let invalid_item = item.replace("100", "0");
        let invalid_repair = repair.replace("dep/kit", "dep/missing");
        let (_target, target) = nova_bundle(
            "target",
            &["dep"],
            &[
                ("replacement.nova", &invalid_item),
                ("override.nova", &invalid_repair),
            ],
        );
        let mut bundles = [target, super::read_bundle("dep", dep_dir.path())];
        super::project_nova_bundles(&mut bundles);
        let issues = lint_bundle(&bundles[0], &bundles);
        for (file, code) in [
            ("replacement.nova", "invalid_item_mass"),
            ("override.nova", "unknown_item"),
        ] {
            assert!(
                issues.iter().any(|(owner, source, issue)| owner == "target"
                    && *source == Some(file)
                    && issue.scenario == file
                    && issue
                        .message
                        .contains(&format!("target/{file}:1:1: ERR[{code}]"))),
                "{issues:?}"
            );
        }
    }

    /// A `.nova` item the cargo fixtures name.
    const ORE_NOVA: &str = "mod \"base\"\nitem base/ore { name = \"Ore\", description = \"A fixture ore\", category = raw, mass_g = 500, target_price_cr = 10 }\n";

    /// A `.nova` `<id>` cargo table with `qty` ore, in a file headed `mod`.
    fn hold_nova(header: &str, keyword: &str, id: &str, qty: u32) -> String {
        if keyword == "item" {
            return format!(
                "mod \"{header}\"\nitem {id} {{ name = \"Hold\", description = \"A hold\", category = raw, mass_g = 500 }}\n"
            );
        }
        format!(
            "mod \"{header}\"\n{keyword} {id} {{ items = [{{ item = base/ore, qty = {qty} }}], rolls = 0 }}\n"
        )
    }

    #[test]
    fn nova_lint_applies_namespace_ownership_to_override_targets() {
        let hold = hold_nova("base", "cargo", "base/hold", 1);
        let check = |source: &str| {
            let (_base_dir, base) = nova_bundle(
                "base",
                &[],
                &[("ore.nova", ORE_NOVA), ("hold.nova", hold.as_str())],
            );
            let (_relay_dir, relay) = nova_bundle("relay", &["base"], &[]);
            let (_refit_dir, refit) = nova_bundle("refit", &["relay"], &[("refit.nova", source)]);
            let mut bundles = [base, relay, refit];
            super::project_nova_bundles(&mut bundles);
            let errors = bundles[2]
                .nova_errors
                .iter()
                .map(|(_, _, message)| message.clone())
                .collect::<Vec<_>>();
            (bundles, errors)
        };

        let (bundles, errors) = check(&hold_nova("refit", "cargo", "base/hold", 7));
        assert!(errors.is_empty(), "{errors:?}");
        assert!(bundles[2].content.iter().any(|(file, item)| file == "refit.nova"
            && matches!(item, LintAsset::Gameplay(asset) if matches!(asset.as_ref(), GameplayAssetType::Cargo(hold) if hold.id.as_str() == "base/hold" && hold.items[0].qty == (7, 7)))));

        for (source, code) in [
            (
                hold_nova("refit", "cargo", "base/ghost", 7),
                "missing_override_target",
            ),
            (
                hold_nova("refit", "cargo", "nobody/hold", 7),
                "foreign_namespace",
            ),
            (
                hold_nova("other", "cargo", "refit/hold", 7),
                "mod_header_mismatch",
            ),
            (
                hold_nova("refit", "item", "base/hold", 7),
                "wrong_override_kind",
            ),
        ] {
            let (_, errors) = check(&source);
            assert!(
                matches!(errors.as_slice(), [error] if error.contains(&"refit/refit.nova:".to_string()) && error.contains(&format!("ERR[{code}]"))),
                "{code}: {errors:?}"
            );
        }
    }

    const PLATE_NOVA: &str = r#"mod "refit"

section base/plate {
  name = "Refit Plate"
  description = "A .nova hull plate."
  integrity = 140
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}
"#;

    #[test]
    fn nova_lint_refuses_a_missing_or_orphan_section_presentation_like_the_load() {
        let plate = PLATE_NOVA.replace("mod \"refit\"", "mod \"base\"");
        let (_base_dir, base) = nova_bundle("base", &[], &[("plate.nova", plate.as_str())]);
        let (_art_dir, art) = nova_bundle(
            "art",
            &[],
            &[(
                "art.content.nova",
                r#"section_presentation { id = "art/ghost", kind = hull() }"#,
            )],
        );
        let mut bundles = vec![base, art];
        super::project_nova_bundles(&mut bundles);
        let errors = |id: &str| {
            bundles
                .iter()
                .find(|bundle| bundle.id == id)
                .map(|bundle| bundle.nova_errors.clone())
                .unwrap_or_default()
        };
        assert!(
            matches!(errors("base").as_slice(), [(_, file, message)]
                if file == "plate.nova"
                    && message.contains("ERR[missing_section_presentation]: section 'base/plate'")),
            "{:?}",
            errors("base")
        );
        assert_eq!(
            errors("art"),
            [(
                "art".to_owned(),
                "art.content.nova".to_owned(),
                "art/art.content.nova: ERR[orphan_section_presentation]: mod `art` dresses section \
                 `art/ghost`, which no .nova section declares"
                    .to_owned()
            )]
        );
    }

    #[test]
    fn nova_lint_refuses_a_missing_asteroid_and_orphan_asteroid_and_ship_presentations_like_the_load(
    ) {
        let (_base_dir, base) = nova_bundle(
            "base",
            &[],
            &[(
                "rock.nova",
                "mod \"base\"\nasteroid base/rock {\n  kind = rock\n}\n",
            )],
        );
        let (_art_dir, art) = nova_bundle(
            "art",
            &[],
            &[(
                "art.content.nova",
                r#"
                    asteroid_presentation { id = "art/ice", texture = "self://ice.png" }
                    ship_presentation { id = "art/skiff", warn_hull_fraction = 0.3 }
                "#,
            )],
        );
        let mut bundles = vec![base, art];
        super::project_nova_bundles(&mut bundles);
        let errors = |id: &str| {
            bundles
                .iter()
                .find(|bundle| bundle.id == id)
                .map(|bundle| bundle.nova_errors.clone())
                .unwrap_or_default()
        };
        assert!(
            matches!(errors("base").as_slice(), [(_, file, message)]
                if file == "rock.nova"
                    && message.contains("ERR[missing_asteroid_presentation]: asteroid 'base/rock'")),
            "{:?}",
            errors("base")
        );
        assert_eq!(
            errors("art"),
            [
                (
                    "art".to_owned(),
                    "art.content.nova".to_owned(),
                    "art/art.content.nova: ERR[orphan_asteroid_presentation]: mod `art` dresses \
                     asteroid `art/ice`, which no .nova asteroid declares"
                        .to_owned()
                ),
                (
                    "art".to_owned(),
                    "art.content.nova".to_owned(),
                    "art/art.content.nova: ERR[orphan_ship_presentation]: mod `art` dresses ship \
                     `art/skiff`, which no .nova ship declares"
                        .to_owned()
                )
            ]
        );
    }

    #[test]
    fn nova_lint_projects_dependencies_and_reports_source_diagnostics() {
        let dep = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let write_mod = |dir: &std::path::Path, deps: Vec<String>, source: &str| {
            let manifest = BundleManifest {
                content: vec!["content.nova".into(), "art.content.nova".into()],
                resources: vec![],
                meta: ModMeta {
                    dependencies: deps,
                    ..Default::default()
                },
                new_game_scenario: None,
                training_scenario: None,
                rock_designs: None,
            };
            std::fs::write(
                dir.join("test.bundle.nova"),
                nova_mod_format::write_bundle(&manifest).unwrap(),
            )
            .unwrap();
            std::fs::write(dir.join("content.nova"), source).unwrap();
            let art = if source.contains("section ore/drive") {
                r#"section_presentation { id = "ore/drive", kind = thruster(mesh = {}) }"#
            } else {
                ""
            };
            std::fs::write(dir.join("art.content.nova"), art).unwrap();
        };
        write_mod(
            dep.path(),
            vec![],
            r#"
item ore/raw { name = "Ore", description = "Raw ore", category = material, mass_g = 100, target_price_cr = 10 }
section ore/drive { name = "Drive", description = "Drive", integrity = 10, density = 1.0, collider = cuboid(1, 1, 1), link_points = [socket(id = "positive_y", pos = (0, 0.5, 0), normal = (0, 1, 0))], kind = thruster(magnitude = 20) }
"#,
        );
        let valid = r#"
item works/plate { name = "Plate", description = "Metal plate", category = material, mass_g = 200, target_price_cr = 10 }
recipe works/plate { inputs { ore/raw = 2 }, outputs { item works/plate = 1 }, duration = 1s }
"#;
        let check = |source| {
            write_mod(target.path(), vec!["ore".into()], source);
            let mut bundles = [
                super::read_bundle("works", target.path()),
                super::read_bundle("ore", dep.path()),
            ];
            super::project_nova_bundles(&mut bundles);
            let issues = lint_bundle(&bundles[0], &bundles)
                .into_iter()
                .map(|(owner, file, issue)| (owner, file.map(str::to_owned), issue))
                .collect::<Vec<_>>();
            (bundles, issues)
        };
        let (bundles, issues) = check(valid);
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(bundles[0].recipes.len(), 1);
        assert_eq!(
            bundles[0].file_of("recipe", "works/plate"),
            Some("content.nova")
        );
        let zero_duration = valid.replace("duration = 1s", "duration = 0s");
        let (_, issues) = check(&zero_duration);
        assert!(
            issues
                .iter()
                .any(|(_, _, issue)| issue.severity == super::LintSeverity::Error
                    && issue.scenario == "content.nova"
                    && issue.message.contains("ERR[invalid_duration]")),
            "zero item recipe duration must fail lint: {issues:?}"
        );
        let (_, issues) = check(
            r#"station works/bad {
  name = "Bad", sections = [{ id = "drive", section = ore/drive, pos = (0, 0, 0) }]
}"#,
        );
        assert!(
            issues
                .iter()
                .any(|(_, _, issue)| issue.severity == super::LintSeverity::Error
                    && issue.scenario == "content.nova"
                    && issue
                        .message
                        .contains("works/content.nova:1:1: ERR[station_thruster]")),
            "{issues:?}"
        );
        let (_, issues) = check("item ??");
        assert!(
            issues
                .iter()
                .any(|(_, _, issue)| issue.message.contains("content.nova: 1:6: ERR[nova_parse]")),
            "{issues:?}"
        );
    }

    /// Whether `message` is a [`ShipPartFault::MissingFamily`] of some
    /// family.
    fn missing_family(message: &str) -> bool {
        ShipPartFamilyType::ALL
            .into_iter()
            .any(|family| ShipPartFault::MissingFamily(family).to_string() == message)
    }

    fn scenario(id: &str, cubemap: &str) -> AssetDraft {
        AssetDraft::Scenario(ScenarioConfig {
            description: String::new(),
            ..ScenarioConfig::new(
                id.to_string(),
                id.to_string(),
                AssetRef::from(cubemap.to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        })
    }

    /// A hull section whose render mesh is `render_mesh` (a resource ref).
    fn section(id: &str, render_mesh: &str) -> AssetDraft {
        let ron = format!(
            r#"(base: (id: "{id}", name: "{id}", description: "", health: 100.0, density: 1.0), kind: Hull((render_mesh: Some("{render_mesh}"))))"#
        );
        AssetDraft::Section(ron::from_str(&ron).expect("section parses"))
    }

    /// A greeble whose model carries the key magenta renders magenta unless
    /// its fixture takes a hull tint, and a hull tint on a model with no key
    /// slot tints nothing: lint refuses both, and passes the base kit.
    #[test]
    fn a_keyed_greeble_with_no_tint_source_is_refused() {
        use nova_ship::prelude::{DecorTintType, ShipStyleConfig, StyleFixtureConfig};

        let mut base = walked("base", &[], &[], Vec::new());
        base.dir = super::workspace_root().join("assets/base");
        let fixture = |id: &str, tint| StyleFixtureConfig {
            id: id.to_string(),
            model: AssetRef::from(format!("self://gltf/greebles/{id}.glb#Scene0")),
            tint,
            ..Default::default()
        };
        let style = |fixtures| ShipStyleConfig {
            id: "probe".to_string(),
            fixtures,
            ..Default::default()
        };
        let faults = super::fixture_tint_faults(
            &base,
            &[],
            &style(vec![
                fixture("civilian_door", DecorTintType::Baked),
                fixture("industrial_stack", DecorTintType::Hull),
            ]),
        );
        assert_eq!(faults.len(), 2, "{faults:?}");
        assert!(faults[0].contains("'civilian_door' carries the key magenta"));
        assert!(faults[1].contains("'industrial_stack' has tint: Hull"));
        let clean = super::fixture_tint_faults(
            &base,
            &[],
            &style(vec![
                fixture("civilian_door", DecorTintType::Hull),
                fixture("industrial_stack", DecorTintType::Baked),
            ]),
        );
        assert!(clean.is_empty(), "{clean:?}");
    }

    fn lint_fixture(draft: AssetDraft) -> LintAsset {
        let draft = match draft.into_content_declaration() {
            Ok(asset) => return LintAsset::Content(Box::new(asset)),
            Err(gameplay) => *gameplay,
        };
        LintAsset::Gameplay(Box::new(match draft {
            AssetDraft::Section(value) => GameplayAssetType::Section(value),
            AssetDraft::Scenario(value) => GameplayAssetType::Scenario(value),
            AssetDraft::Palette(value) => GameplayAssetType::Palette(value.palette),
            AssetDraft::Ship(value) => GameplayAssetType::Ship(value),
            AssetDraft::Item(value) => GameplayAssetType::Item(value),
            AssetDraft::Station(value) => GameplayAssetType::Station(value),
            AssetDraft::StartRole(value) => GameplayAssetType::StartRole(value),
            AssetDraft::Job(value) => GameplayAssetType::Job(value),
            AssetDraft::Cargo(value) => GameplayAssetType::Cargo(value),
            AssetDraft::Recipe(value) => GameplayAssetType::Recipe(value),
            AssetDraft::ResearchNode(value) => GameplayAssetType::ResearchNode(value),
            AssetDraft::Encounter(value) => GameplayAssetType::Encounter(value),
            _ => unreachable!("presentation assets returned above"),
        }))
    }

    /// A walked bundle from its id, declared deps, declared resources, and
    /// content items (its scenario/section views are derived, as `read_bundle`
    /// does).
    fn walked(
        id: &str,
        deps: &[&str],
        resources: &[&str],
        content: Vec<AssetDraft>,
    ) -> WalkedBundle {
        let scenarios = content
            .iter()
            .filter_map(|c| match c {
                AssetDraft::Scenario(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        let sections = content
            .iter()
            .filter_map(|c| match c {
                AssetDraft::Section(s) => Some(s.as_ref().clone()),
                _ => None,
            })
            .collect();
        let campaigns = content
            .iter()
            .filter_map(|c| match c {
                AssetDraft::Campaign(c) => Some(c.clone()),
                _ => None,
            })
            .collect();
        let ships = content
            .iter()
            .filter_map(|c| match c {
                AssetDraft::Ship(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        let lessons = content
            .iter()
            .filter_map(|c| match c {
                AssetDraft::Lesson(lesson) => Some(lesson.clone()),
                _ => None,
            })
            .collect();
        let ui_themes = content
            .iter()
            .filter_map(|c| match c {
                AssetDraft::UiTheme(theme) => Some(theme.as_ref().clone()),
                _ => None,
            })
            .collect();
        let items = content
            .iter()
            .filter_map(|c| match c {
                AssetDraft::Item(design) => Some(design.clone()),
                _ => None,
            })
            .collect();
        let recipes = content
            .iter()
            .filter_map(|c| match c {
                AssetDraft::Recipe(recipe) => Some(recipe.clone()),
                _ => None,
            })
            .collect();
        let research_nodes = content
            .iter()
            .filter_map(|c| match c {
                AssetDraft::ResearchNode(node) => Some(node.clone()),
                _ => None,
            })
            .collect();
        WalkedBundle {
            id: id.to_string(),
            dir: std::path::PathBuf::new(),
            manifest: BundleManifest {
                content: Vec::new(),
                resources: resources.iter().map(|s| s.to_string()).collect(),
                meta: ModMeta {
                    dependencies: deps.iter().map(|s| s.to_string()).collect(),
                    ..Default::default()
                },
                new_game_scenario: None,
                training_scenario: None,
                rock_designs: None,
            },
            items,
            sections,
            ships,
            stations: Vec::new(),
            start_roles: Vec::new(),
            job_designs: Vec::new(),
            cargo_tables: Vec::new(),
            recipes,
            research_nodes,
            encounters: Vec::new(),
            music_tracks: Vec::new(),
            scenarios,
            campaigns,
            lessons,
            ui_themes,
            styles: Vec::new(),
            palettes: Vec::new(),
            // The tests do not exercise multi-file provenance; a single
            // synthetic file name carries every item.
            content: content
                .into_iter()
                .map(|c| ("content.content.nova".to_string(), lint_fixture(c)))
                .collect(),
            acks: Vec::new(),
            sound_faults: Vec::new(),
            asteroids: nova_scenario::prelude::KnownAsteroidDesigns::default(),
            nova: Vec::new(),
            nova_errors: Vec::new(),
            content_errors: Vec::new(),
        }
    }

    /// The messages `lint_bundle` raised for `bundle` against `all`.
    fn messages(bundle: &WalkedBundle, all: &[WalkedBundle]) -> Vec<String> {
        lint_bundle(bundle, all)
            .into_iter()
            .map(|(_, _, issue)| issue.message)
            .collect()
    }

    fn count_containing(msgs: &[String], needle: &str) -> usize {
        msgs.iter().filter(|m| m.contains(needle)).count()
    }

    /// A 16-bit mono PCM WAV of `samples` at 44.1 kHz.
    fn wav(samples: impl ExactSizeIterator<Item = f32>) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        for field in [
            16u32.to_le_bytes().as_slice(),
            &1u16.to_le_bytes(),
            &1u16.to_le_bytes(),
        ] {
            bytes.extend_from_slice(field);
        }
        bytes.extend_from_slice(&44_100u32.to_le_bytes());
        bytes.extend_from_slice(&88_200u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for sample in samples {
            bytes.extend_from_slice(&((sample * f32::from(i16::MAX)) as i16).to_le_bytes());
        }
        bytes
    }

    /// The engine levels every sound at load, so a file it cannot level is an
    /// authoring error: undecodable, silent, or not there. A sound that plays
    /// passes, and a declared resource that is not a sound is not measured.
    #[test]
    fn a_sound_file_that_cannot_be_decoded_or_is_silent_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let sounds = dir.path().join("sounds");
        std::fs::create_dir_all(&sounds).unwrap();
        let tone =
            (0..22_050).map(|n| 0.1 * (std::f32::consts::TAU * 1000.0 * n as f32 / 44_100.0).sin());
        std::fs::write(sounds.join("tone.wav"), wav(tone)).unwrap();
        std::fs::write(
            sounds.join("silent.wav"),
            wav(std::iter::repeat_n(0.0, 22_050)),
        )
        .unwrap();
        std::fs::write(sounds.join("broken.wav"), b"not a sound file").unwrap();
        std::fs::write(dir.path().join("notes.txt"), b"not a sound either").unwrap();
        let manifest = BundleManifest {
            content: Vec::new(),
            resources: [
                "sounds/tone.wav",
                "sounds/silent.wav",
                "sounds/broken.wav",
                "sounds/gone.ogg",
                "notes.txt",
            ]
            .map(str::to_string)
            .to_vec(),
            meta: ModMeta::default(),
            new_game_scenario: None,
            training_scenario: None,
            rock_designs: None,
        };
        std::fs::write(
            dir.path().join("sounds.bundle.nova"),
            nova_mod_format::write_bundle(&manifest).unwrap(),
        )
        .unwrap();

        let bundle = super::read_bundle("sounds", dir.path());
        let issues: Vec<_> = lint_bundle(&bundle, &[])
            .into_iter()
            .filter(|(_, _, issue)| issue.message.starts_with("sound "))
            .collect();
        let refused: Vec<&str> = issues
            .iter()
            .map(|(_, _, issue)| issue.scenario.as_str())
            .collect();
        assert_eq!(
            refused,
            ["sounds/silent.wav", "sounds/broken.wav", "sounds/gone.ogg"],
            "only the files the engine cannot level are refused: {issues:?}"
        );
        assert!(issues
            .iter()
            .all(|(_, _, issue)| issue.severity == LintSeverity::Error));
        let message = |resource: &str| {
            &issues
                .iter()
                .find(|(_, _, issue)| issue.scenario == resource)
                .unwrap()
                .2
                .message
        };
        assert!(message("sounds/silent.wav").contains("is silent"));
        assert!(message("sounds/broken.wav").contains("cannot be decoded"));
        assert!(message("sounds/gone.ogg").contains("cannot be read"));
    }

    /// A generated-ship part fault belongs to the pack that authored the bad
    /// definition. A `--target` lint must not blame the target for a base
    /// stat, and a whole-tree lint must not repeat the base fault per mod.
    /// Two bundles that each define one item id, with no dependency between
    /// them, are both reported, as the merge refuses both when a player
    /// enables them together.
    #[test]
    fn two_unrelated_bundles_defining_one_item_are_both_reported() {
        let core = || {
            AssetDraft::Item(ItemDesign {
                id: ItemDesignId::from("core"),
                name: "Core".to_string(),
                about: "A fixture item.".to_string(),
                category: ItemCategoryType::Parts,
                mass_g: 1_000,
                target_price_cr: 7,
            })
        };
        let all = vec![
            walked(
                "base",
                &[],
                &[],
                item_catalog()
                    .into_iter()
                    .map(AssetDraft::Item)
                    .chain(recipe_catalog().into_iter().map(AssetDraft::Recipe))
                    .collect(),
            ),
            walked("a", &[], &[], vec![core()]),
            walked("b", &[], &[], vec![core()]),
        ];
        let report_ids = ["a", "b"].into_iter().map(str::to_string).collect();
        let mut reported: Vec<(String, String)> = build_report(&all, &report_ids, None)
            .findings
            .into_iter()
            .filter(|finding| {
                // The fixture base carries no research tree, so its tree
                // faults are reported too; only the item rule is under test.
                finding.element == "items"
                    && finding.severity == ReportSeverity::Error
                    && finding.message.starts_with("item ")
            })
            .map(|finding| (finding.bundle, finding.message))
            .collect();
        reported.sort();
        let message = "item 'core' is defined by 'a' and 'b', and neither depends on the other";
        assert_eq!(
            reported,
            [
                ("a".to_string(), message.to_string()),
                ("b".to_string(), message.to_string()),
            ]
        );
    }

    #[test]
    fn a_ship_part_stat_fault_is_reported_once_against_its_authoring_bundle() {
        let hull = |id: &str, health: f32| -> AssetDraft {
            let ron = format!(
                r#"(base: (id: "{id}", name: "{id}", description: "", health: {health:?}, density: 1.0), kind: Hull((render_mesh: None)))"#
            );
            AssetDraft::Section(ron::from_str(&ron).expect("section parses"))
        };
        let all = vec![
            walked("base", &[], &[], vec![hull("base_hull", -1.0)]),
            walked("mod", &[], &[], vec![hull("mod_hull", -2.0)]),
        ];
        let located = |report_ids: &[&str]| -> Vec<(String, String, Option<String>)> {
            let report_ids = report_ids.iter().map(|id| id.to_string()).collect();
            let mut located: Vec<_> = build_report(&all, &report_ids, None)
                .findings
                .into_iter()
                .filter(|finding| finding.message.contains("generated ship part"))
                .map(|finding| (finding.bundle, finding.element, finding.file))
                .collect();
            located.sort();
            located
        };
        let expected = vec![
            (
                "base".to_string(),
                "base_hull".to_string(),
                Some("content.content.nova".to_string()),
            ),
            (
                "mod".to_string(),
                "mod_hull".to_string(),
                Some("content.content.nova".to_string()),
            ),
        ];

        assert_eq!(located(&["mod"]), expected, "target lint");
        assert_eq!(located(&["base", "mod"]), expected, "whole-tree lint");
        let target_ids = std::iter::once("mod".to_string()).collect();
        let markdown = build_report(&all, &target_ids, Some("mod".to_string())).to_markdown();
        assert!(
            markdown.contains("## base") && markdown.contains("`base_hull`"),
            "the target report lists the base fault under base:\n{markdown}"
        );

        // A family base itself lacks is base's fault, not the target's.
        let empty = vec![
            walked("base", &[], &[], Vec::new()),
            walked("mod", &[], &[], Vec::new()),
        ];
        let missing: Vec<String> = build_report(&empty, &target_ids, None)
            .findings
            .into_iter()
            .filter(|finding| missing_family(&finding.message))
            .map(|finding| finding.bundle)
            .collect();
        assert!(
            !missing.is_empty() && missing.iter().all(|bundle| bundle == "base"),
            "base's missing families are reported against base: {missing:?}"
        );
    }

    /// Two mods that do not depend on each other can each overlay base's only
    /// cargo intake with an unusable one. Each catalog then lacks the family,
    /// and the whole-tree report names both mods and never base.
    #[test]
    fn two_unrelated_mods_missing_same_ship_part_family_are_each_reported() {
        let socketed = |id: &str, sockets: &[[f32; 3]], kind: &str| -> AssetDraft {
            let links: Vec<String> = sockets
                .iter()
                .enumerate()
                .map(|(index, [x, y, z])| {
                    format!(
                        "(id: \"link_{index}\", position: ({:?}, {:?}, {:?}), normal: ({x:?}, {y:?}, {z:?}))",
                        x * 0.5,
                        y * 0.5,
                        z * 0.5
                    )
                })
                .collect();
            let ron = format!(
                r#"(base: (id: "{id}", name: "{id}", description: "", health: 100.0, density: 1.0, link_points: [{}]), kind: {kind})"#,
                links.join(", ")
            );
            AssetDraft::Section(ron::from_str(&ron).expect("section parses"))
        };
        let intake = |sockets: &[[f32; 3]]| {
            socketed(
                "intake",
                sockets,
                r#"CargoIntake((render_mesh: "self://intake.glb#Scene0", canister_mesh: "self://canister.glb#Scene0", door_sound: "self://door.wav", eject_sound: "self://eject.wav", take_sound: "self://take.wav", capture_gap: 1.0, aperture_width: 8.0, aperture_height: 8.0, eject_speed: 3.0, pull_range: 40.0, pull_speed: 5.0))"#,
            )
        };
        let base = vec![
            socketed(
                "hull",
                &[
                    [1.0, 0.0, 0.0],
                    [-1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, -1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [0.0, 0.0, -1.0],
                ],
                "Hull((render_mesh: None))",
            ),
            socketed(
                "controller",
                &[[0.0, 0.0, -1.0]],
                "Controller((steering_lag: 0.5, max_torque: 100.0))",
            ),
            socketed(
                "thruster",
                &[[0.0, 0.0, -1.0]],
                "Thruster((magnitude: 1.0))",
            ),
            intake(&[[0.0, 0.0, 1.0]]),
            socketed(
                "dock",
                &[
                    [1.0, 0.0, 0.0],
                    [-1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, -1.0, 0.0],
                    [0.0, 0.0, 1.0],
                ],
                "Docking((capture_distance: 10.0, capture_angle: 15.0, maximum_relative_speed: 5.0, maximum_relative_angular_speed: 5.0))",
            ),
        ];
        let mut base = base;
        let recipes: Vec<_> = base
            .iter()
            .filter_map(|content| match content {
                AssetDraft::Section(section) => Some(AssetDraft::Recipe(
                    nova_gameplay::test_support::test_section_recipe(
                        &section.base.id,
                        &[("base/Panel", 1)],
                    ),
                )),
                _ => None,
            })
            .collect();
        base.extend(recipes);
        let all = vec![
            walked("base", &[], &[], base),
            walked("left", &["base"], &[], vec![intake(&[])]),
            walked("right", &["base"], &[], vec![intake(&[])]),
        ];
        let report_ids = ["base", "left", "right"]
            .into_iter()
            .map(str::to_string)
            .collect();

        let mut missing: Vec<(String, String)> = build_report(&all, &report_ids, None)
            .findings
            .into_iter()
            .filter(|finding| missing_family(&finding.message))
            .map(|finding| (finding.bundle, finding.message))
            .collect();
        missing.sort();
        let message = ShipPartFault::MissingFamily(ShipPartFamilyType::CargoIntake).to_string();
        assert_eq!(
            missing,
            [
                ("left".to_string(), message.clone()),
                ("right".to_string(), message),
            ]
        );
    }

    /// The two exit faults ([`CellGridFault::ObliqueExit`],
    /// [`CellGridFault::SocketOnExitFace`]) are `UnlanedExit` faults, reported
    /// against the pack that authors them exactly like an `InvalidStat`.
    #[test]
    fn an_unlaned_exit_is_reported_once_against_its_authoring_bundle() {
        let bay = |id: &str| -> AssetDraft {
            let ron = format!(
                r#"(base: (id: "{id}", name: "{id}", description: "", health: 100.0, density: 1.0, link_points: [(id: "socket", position: (0.0, 0.0, -0.5), normal: (0.0, 0.0, -1.0))]), kind: Torpedo((ammo: "base/Torpedo", spawn_offset: (1.0, 1.0, 0.0), spawn_rotation: (0.0, 0.0, 0.0, 1.0), fire_rate: 1.0, spawner_speed: 80.0, projectile_lifetime: 100.0, arm_time: 0.5, arm_distance: 50.0, nav_constant: 3.0, blast_radius: 300.0, blast_damage: 750.0)))"#
            );
            AssetDraft::Section(ron::from_str(&ron).expect("section parses"))
        };
        let all = vec![
            walked("base", &[], &[], vec![bay("base_bay")]),
            walked("mod", &[], &[], vec![bay("mod_bay")]),
        ];
        // The bundles ship no floor parts, so a whole-tree build also raises
        // `MissingFamily` faults; filter down to the exit fault under test.
        let located =
            |report_ids: &[&str]| -> Vec<(String, String, Option<String>, ReportSeverity)> {
                let report_ids = report_ids.iter().map(|id| id.to_string()).collect();
                let mut located: Vec<_> = build_report(&all, &report_ids, None)
                    .findings
                    .into_iter()
                    .filter(|finding| {
                        finding
                            .message
                            .contains("fires down a direction that is not cardinal")
                    })
                    .map(|finding| {
                        (
                            finding.bundle,
                            finding.element,
                            finding.file,
                            finding.severity,
                        )
                    })
                    .collect();
                located.sort_by_key(|(bundle, element, ..)| (bundle.clone(), element.clone()));
                located
            };
        let expected = vec![
            (
                "base".to_string(),
                "base_bay".to_string(),
                Some("content.content.nova".to_string()),
                ReportSeverity::Error,
            ),
            (
                "mod".to_string(),
                "mod_bay".to_string(),
                Some("content.content.nova".to_string()),
                ReportSeverity::Error,
            ),
        ];

        assert_eq!(located(&["mod"]), expected, "target lint");
        assert_eq!(located(&["base", "mod"]), expected, "whole-tree lint");
    }

    #[test]
    fn an_undeclared_self_ref_is_reported_once_for_a_multi_scenario_bundle() {
        // Two scenarios; the FIRST carries one undeclared self:// ref. The
        // membership check must fire ONCE, not once per scenario - the
        // pre-refactor loop nested the content walk inside the scenario loop
        // and double-reported.
        let b = walked(
            "mod",
            &[],
            &["textures/base.png"],
            vec![
                scenario("a", "self://textures/missing.png"),
                scenario("b", "self://textures/base.png"),
            ],
        );
        let msgs = messages(&b, std::slice::from_ref(&b));
        assert_eq!(
            count_containing(&msgs, "self://textures/missing.png"),
            1,
            "reported exactly once, not per scenario: {msgs:?}"
        );
    }

    #[test]
    fn a_section_only_bundle_still_gets_its_refs_checked() {
        // A bundle with ZERO scenarios (only a section). The pre-refactor loop
        // was nested in `for scenario in scenarios`, so a scenario-less bundle
        // skipped the membership check entirely; the refactor checks content
        // regardless of scenario count.
        let b = walked(
            "artmod",
            &[],
            &[],
            vec![section("hull", "self://models/hull.glb")],
        );
        let msgs = messages(&b, std::slice::from_ref(&b));
        assert_eq!(
            count_containing(&msgs, "self://models/hull.glb"),
            1,
            "a section-only bundle's undeclared ref is still caught: {msgs:?}"
        );
        assert!(
            msgs.iter().any(|m| m.starts_with("section ")),
            "the finding is attributed to the section: {msgs:?}"
        );
    }

    #[test]
    fn a_valid_dep_ref_across_the_walked_set_is_clean() {
        let art = walked("art", &[], &["textures/sky.png"], vec![]);
        let consumer = walked(
            "consumer",
            &["art"],
            &[],
            vec![scenario("c", "dep://art/textures/sky.png")],
        );
        let all = vec![art, consumer];
        let msgs = messages(&all[1], &all);
        assert!(
            !msgs.iter().any(|m| m.contains("dep://")),
            "a declared dep + declared resource lints clean: {msgs:?}"
        );
    }

    #[test]
    fn dep_ref_static_lint_flags_every_bad_case() {
        // `WalkedBundle` is not `Clone`, so each sub-case rebuilds the `art`
        // dependency (ships `textures/sky.png`) fresh alongside its consumer.

        // Undeclared resource OF a declared dependency.
        let all = vec![
            walked("art", &[], &["textures/sky.png"], vec![]),
            walked(
                "consumer",
                &["art"],
                &[],
                vec![scenario("c", "dep://art/textures/missing.png")],
            ),
        ];
        assert!(
            messages(&all[1], &all)
                .iter()
                .any(|m| m.contains("undeclared resource 'dep://art/textures/missing.png'")),
            "an undeclared dependency resource is flagged"
        );

        // A dep that is NOT declared as a dependency.
        let all = vec![
            walked("art", &[], &["textures/sky.png"], vec![]),
            walked(
                "consumer",
                &[],
                &[],
                vec![scenario("c", "dep://art/textures/sky.png")],
            ),
        ];
        assert!(
            messages(&all[1], &all)
                .iter()
                .any(|m| m.contains("not a declared dependency")),
            "a ref to a non-declared dependency is flagged"
        );

        // dep://base to a DECLARED base resource is valid WITHOUT the consumer
        // declaring base (base is the implicit universal dependency).
        let all = vec![
            walked("base", &[], &["textures/cubemap.png"], vec![]),
            walked(
                "consumer",
                &[],
                &[],
                vec![scenario("c", "dep://base/textures/cubemap.png")],
            ),
        ];
        assert!(
            !messages(&all[1], &all)
                .iter()
                .any(|m| m.contains("dep://base")),
            "dep://base to a declared base resource lints clean without declaring base: {:?}",
            messages(&all[1], &all)
        );

        // dep://base to an UNDECLARED base resource is still flagged.
        let all = vec![
            walked("base", &[], &["textures/cubemap.png"], vec![]),
            walked(
                "consumer",
                &[],
                &[],
                vec![scenario("c", "dep://base/textures/missing.png")],
            ),
        ];
        assert!(
            messages(&all[1], &all)
                .iter()
                .any(|m| m.contains("undeclared resource 'dep://base/textures/missing.png'")),
            "an undeclared base resource is flagged"
        );
    }

    /// A generated scenario on `world`, with no handlers: the world checks
    /// below read the block, not the script.
    fn generated_scenario(id: &str, world: ScenarioWorldType) -> AssetDraft {
        AssetDraft::Scenario(ScenarioConfig {
            world,
            ..ScenarioConfig::new(
                id.to_string(),
                id.to_string(),
                AssetRef::from("dep://base/textures/cubemap.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        })
    }

    /// A bounded world must fit the streamed window: a radius past
    /// `OPEN_WORLD_BOUNDS_RADIUS_MAX` is an Error, one at the limit is clean.
    #[test]
    fn a_bounds_radius_past_the_streamed_window_is_a_lint_error() {
        let bounded = |radius: f32| {
            ScenarioWorldType::Generated(GeneratedWorldConfig {
                loot_table: None,
                seed: Some(1),
                bounds: Some(ScenarioBoundsConfig {
                    position: Meters3::ZERO,
                    radius: Meters(radius),
                }),
                extent: WorldExtentType::Unbounded,
                interface: InterfaceFeatureType::ALL.to_vec(),
            })
        };
        let all = vec![
            walked("base", &[], &["textures/cubemap.png"], vec![]),
            walked(
                "mod",
                &[],
                &[],
                vec![
                    generated_scenario("wide", bounded(OPEN_WORLD_BOUNDS_RADIUS_MAX.0 + 1.0)),
                    generated_scenario("fits", bounded(OPEN_WORLD_BOUNDS_RADIUS_MAX.0)),
                ],
            ),
        ];
        let msgs = messages(&all[1], &all);
        let radius: Vec<&String> = msgs
            .iter()
            .filter(|m| m.contains("bounds radius"))
            .collect();
        assert_eq!(
            radius.len(),
            1,
            "exactly the wide scenario errors: {msgs:?}"
        );
        assert!(radius[0].contains("80001"), "{}", radius[0]);
    }

    /// A one-sector scenario on cell (0, 0, 0): the player spawns at
    /// `player`, a light stands at `light` and the bounds sphere of `radius`
    /// stands at the origin.
    fn one_sector(player: f32, light: f32, radius: f32) -> ScenarioConfig {
        let ron = format!(
            r#"(
            id: "one_sector",
            name: "One Sector",
            description: "",
            cubemap: "dep://base/textures/cubemap.png",
            world: Generated((
                seed: Some(1),
                bounds: Some((position: (0.0, 0.0, 0.0), radius: {radius:.1})),
                extent: Sectors([(x: 0, y: 0, z: 0)]),
                interface: [],
            )),
            events: [
                (
                    name: OnStart,
                    actions: [
                        SpawnScenarioObject((
                            base: (id: "player", name: "Player", position: ({player:.1}, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0)),
                            kind: Spaceship((
                                initial_velocity: (0.0, 0.0, 0.0),
                                controller: Player(()),
                                design: Inline((sections: [], voice: (warn_hull_fraction: 0.3))),
                                inventory: {{}},
                                lootable: false,
                                credits: 0,
                            )),
                        )),
                        SpawnScenarioObject((
                            base: (id: "key", name: "Key", position: (0.0, 0.0, {light:.1}), rotation: (0.0, 0.0, 0.0, 1.0)),
                            kind: Light(Directional(
                                illuminance: 1000.0,
                                color: Srgba((red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)),
                                shadows: false,
                                aim: None,
                            )),
                        )),
                    ],
                ),
            ],
        )"#
        );
        let scenario: ScenarioConfig = ron::from_str(&ron).expect("scenario parses");
        scenario
    }

    /// The findings [`extent_issues`] gives, with their severity.
    fn extent_findings(scenario: &ScenarioConfig) -> Vec<(LintSeverity, String)> {
        extent_issues(scenario)
            .into_iter()
            .map(|issue| (issue.severity, issue.message))
            .collect()
    }

    /// Everything inside the one cell, which spans 16 km either way of the
    /// origin, is clean.
    #[test]
    fn a_one_sector_world_that_keeps_inside_its_cell_is_clean() {
        assert_eq!(
            extent_findings(&one_sector(15_000.0, -15_000.0, 2_000.0)),
            []
        );
    }

    #[test]
    fn a_player_spawn_outside_the_extent_is_a_lint_error() {
        assert_eq!(
            extent_findings(&one_sector(17_000.0, 0.0, 2_000.0)),
            [(
                LintSeverity::Error,
                "the player ship 'player' spawns in the cell (1, 0, 0), outside `extent`; the \
                 world would stream around it in empty space"
                    .to_string()
            )]
        );
    }

    #[test]
    fn a_bounds_sphere_past_the_extent_is_a_lint_error() {
        assert_eq!(
            extent_findings(&one_sector(0.0, 0.0, 16_500.0)),
            [(
                LintSeverity::Error,
                "the `bounds` sphere reaches the cell (-1, -1, -1), which `extent` does not \
                 list; keep the sphere inside the extent cells"
                    .to_string()
            )]
        );
    }

    #[test]
    fn an_object_outside_the_extent_is_a_lint_warning() {
        assert_eq!(
            extent_findings(&one_sector(0.0, 40_000.0, 2_000.0)),
            [(
                LintSeverity::Warn,
                "'key' stands in the cell (0, 0, 1), outside `extent`, in empty space".to_string()
            )]
        );
    }

    /// The base `new_game_scenario` is the one start that takes the typed
    /// seed, so it must declare `world: Generated((seed: None))` on every
    /// cell; a void, a fixed-seed or a bounded start is an Error.
    #[test]
    fn a_new_game_start_that_takes_no_session_seed_is_a_lint_error() {
        let session = ScenarioWorldType::Generated(GeneratedWorldConfig {
            loot_table: None,
            seed: None,
            bounds: None,
            extent: WorldExtentType::Unbounded,
            interface: InterfaceFeatureType::ALL.to_vec(),
        });
        let fixed = ScenarioWorldType::Generated(GeneratedWorldConfig {
            loot_table: None,
            seed: Some(3),
            bounds: None,
            extent: WorldExtentType::Unbounded,
            interface: InterfaceFeatureType::ALL.to_vec(),
        });
        let one_sector = ScenarioWorldType::Generated(GeneratedWorldConfig {
            loot_table: None,
            seed: None,
            bounds: None,
            extent: WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]),
            interface: InterfaceFeatureType::ALL.to_vec(),
        });
        for (start, world, clean) in [
            ("open_world", session, true),
            ("bounded", fixed, false),
            ("one_sector", one_sector, false),
            (
                "void",
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
                false,
            ),
        ] {
            let mut base = walked(
                "base",
                &[],
                &["textures/cubemap.png"],
                vec![generated_scenario(start, world)],
            );
            base.manifest.new_game_scenario = Some(start.to_string());
            let msgs = messages(&base, std::slice::from_ref(&base));
            assert_eq!(
                count_containing(&msgs, "new_game_scenario") == 0,
                clean,
                "start '{start}': {msgs:?}"
            );
        }
    }

    /// The first mission launches with no world setup, so the base
    /// `training_scenario` must be a scenario that exists and brings its own
    /// world.
    #[test]
    fn a_training_start_that_is_missing_or_takes_a_session_seed_is_a_lint_error() {
        let session = ScenarioWorldType::Generated(GeneratedWorldConfig {
            loot_table: None,
            seed: None,
            bounds: None,
            extent: WorldExtentType::Unbounded,
            interface: InterfaceFeatureType::ALL.to_vec(),
        });
        let void = ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD);
        for (start, scenarios, clean) in [
            (
                "drills",
                vec![generated_scenario("drills", void.clone())],
                true,
            ),
            (
                "open_world",
                vec![generated_scenario("open_world", session)],
                false,
            ),
            ("missing", vec![generated_scenario("drills", void)], false),
        ] {
            let mut base = walked("base", &[], &["textures/cubemap.png"], scenarios);
            base.manifest.training_scenario = Some(start.to_string());
            let msgs = messages(&base, std::slice::from_ref(&base));
            assert_eq!(
                count_containing(&msgs, "training_scenario") == 0,
                clean,
                "start '{start}': {msgs:?}"
            );
        }
    }

    #[test]
    fn lint_checks_rock_selection_ids_not_look_presets() {
        let declared = |extra: &[(&str, &str)]| {
            KnownAsteroidDesigns::new(
                [
                    ("base/rock", "rock"),
                    ("base/metal", "metal"),
                    ("base/ice", "ice"),
                    ("base/carbon", "carbon"),
                ]
                .iter()
                .chain(extra)
                .map(|(id, kind)| ((*id).into(), (*kind).into())),
            )
        };
        let mut base = walked("base", &[], &[], vec![]);
        let manifest =
            nova_mod_format::parse_bundle(include_str!("../../../assets/base/base.bundle.nova"))
                .unwrap();
        base.manifest.rock_designs = manifest.rock_designs;
        base.asteroids = declared(&[]);
        let mut granite = walked("granite", &["base"], &[], vec![]);
        granite.asteroids = declared(&[("granite/granite", "rock")]);
        let mut slush = walked("slush", &["base"], &[], vec![]);
        slush.asteroids = declared(&[("base/ice", "rock")]);
        let all = vec![base, granite, slush];

        assert_eq!(
            count_containing(&messages(&all[0], &all), "rock_designs"),
            0
        );
        assert_eq!(
            count_containing(&messages(&all[1], &all), "rock_designs"),
            0
        );
        assert_eq!(
            count_containing(&messages(&all[2], &all), "rock_designs"),
            0
        );
        let mut all = all;
        all[0].manifest.rock_designs.as_mut().unwrap().default = "base/missing".into();
        let msgs = messages(&all[0], &all);
        assert!(
            msgs.iter()
                .any(|m| m.contains("rock_designs names unknown .nova asteroid 'base/missing'")),
            "{msgs:?}"
        );
    }

    #[test]
    fn a_bare_asset_ref_is_a_lint_error() {
        // A scheme-less asset ref (the retired bare convention) is now an
        // Error - it no longer resolves, so it is caught at author time.
        let b = walked("mod", &[], &[], vec![scenario("s", "textures/cubemap.png")]);
        let msgs = messages(&b, std::slice::from_ref(&b));
        assert!(
            msgs.iter()
                .any(|m| m.contains("references asset 'textures/cubemap.png' with no scheme")),
            "a bare asset ref is flagged: {msgs:?}"
        );
        // A schemed ref is clean (base ships the resource in the walked set).
        let all = vec![
            walked("base", &[], &["textures/cubemap.png"], vec![]),
            walked(
                "mod",
                &[],
                &[],
                vec![scenario("s", "dep://base/textures/cubemap.png")],
            ),
        ];
        assert!(
            !messages(&all[1], &all)
                .iter()
                .any(|m| m.contains("no scheme")),
            "a schemed ref is not flagged as bare"
        );
    }

    /// The flight rig reserves its sources for as long as the player's ship
    /// exists, so WHERE the spawn is authored cannot change the answer. A
    /// player staged from inside a `Sequence` beat was invisible to the flat
    /// read of each handler's own action list, and a mod could ship a Space
    /// binding that silently fired the burn as well as the guns.
    #[test]
    fn an_input_overlap_is_found_on_a_player_staged_inside_a_sequence_step() {
        let ron = r#"(
            id: "staged_player",
            name: "Staged Player",
            description: "",
            cubemap: "dep://base/textures/cubemap.png",
            world: Void((interface: [Map, Hull, Inventory])),
            events: [
                (
                    name: OnStart,
                    actions: [
                        Sequence((
                            key: "arrival",
                            steps: [
                                (
                                    after: Some(2.0),
                                    actions: [
                                        SpawnScenarioObject((
                                            base: (id: "player", name: "Player", position: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0)),
                                            kind: Spaceship((
                                                initial_velocity: (0.0, 0.0, 0.0),
                                                controller: Player((
                                                    input_mapping: {
                                                        "guns": [ Keyboard(Space) ],
                                                    },
                                                )),
                                                design: Inline((sections: [], voice: (warn_hull_fraction: 0.3))),
                                                inventory: {},
                                                lootable: false,
                                                credits: 0,
                                            )),
                                        )),
                                    ],
                                ),
                            ],
                        )),
                    ],
                ),
            ],
        )"#;
        let staged: ScenarioConfig = ron::from_str(ron).expect("scenario parses");

        let overlaps = scenario_input_overlaps(
            &staged,
            &KnownSections::default(),
            &KnownShipDesigns::default(),
        );

        assert_eq!(
            overlaps.len(),
            1,
            "the staged player's Space binding still collides with the flight rig: {overlaps:?}"
        );
        assert_eq!(overlaps[0].0, "guns");
    }

    /// A player ship of one section of catalog `prototype`, bound to `source`.
    fn bound_player(prototype: &str, source: &str) -> ScenarioConfig {
        let ron = format!(
            r#"(
            id: "bound",
            name: "Bound",
            description: "",
            cubemap: "dep://base/textures/cubemap.png",
            world: Void((interface: [Map, Hull, Inventory])),
            events: [
                (
                    name: OnStart,
                    actions: [
                        SpawnScenarioObject((
                            base: (id: "player", name: "Player", position: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0)),
                            kind: Spaceship((
                                initial_velocity: (0.0, 0.0, 0.0),
                                controller: Player((
                                    input_mapping: {{
                                        "part": [ {source} ],
                                    }},
                                )),
                                design: Inline((
                                    sections: [
                                        (id: "part", position: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), source: Prototype(id: "{prototype}")),
                                    ],
                                    voice: (warn_hull_fraction: 0.3),
                                )),
                                inventory: {{}},
                                lootable: false,
                                credits: 0,
                            )),
                        )),
                    ],
                ),
            ],
        )"#
        );
        let scenario: ScenarioConfig = ron::from_str(&ron).expect("scenario parses");
        scenario
    }

    /// The left bumper is free look and the torpedo default: a bay launches
    /// only while the weapons are hot and pad free look is off while they are.
    /// The exemption is the bay's alone: the same source on a turret is an
    /// overlap, and so is the retired bay default on the left trigger.
    #[test]
    fn a_shared_default_source_is_exempt_for_its_own_section_kind_only() {
        let catalog = crate::generation::build_section_catalog();
        let sections = KnownSections::from_configs(&catalog);
        let overlaps = |prototype: &str, source: &str| {
            scenario_input_overlaps(
                &bound_player(prototype, source),
                &sections,
                &KnownShipDesigns::default(),
            )
            .len()
        };

        assert_eq!(overlaps("base/torpedo_section", "Gamepad(LeftTrigger)"), 0);
        assert_eq!(
            overlaps("base/pdc_kinetic_turret_section", "Gamepad(LeftTrigger)"),
            1
        );
        assert_eq!(
            overlaps("base/torpedo_section", "Gamepad(LeftTrigger2)"),
            1,
            "the left trigger raises the weapons, so a bay on it launches on the raise"
        );
    }
}
