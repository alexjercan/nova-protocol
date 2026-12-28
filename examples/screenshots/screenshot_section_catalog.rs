//! Capture bare catalog sections with the section showcase rig.

#[path = "shared/showcase.rs"]
mod showcase;

use bevy::prelude::*;
use clap::{Parser, ValueEnum};
use nova_protocol::prelude::*;

#[derive(Parser)]
struct Cli {
    #[arg(value_enum, required_unless_present = "refresh_cards")]
    variant: Option<Variant>,
    /// Capture the 18 older wiki cards in one run.
    #[arg(long, conflicts_with = "variant")]
    refresh_cards: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Variant {
    HeavyRailgun,
    CapitalBulkhead,
    TrussHull,
    SolarPanel,
    LongMiningBeam,
    WideIntake,
    DartTorpedo,
    ArmouredController,
    WideDockingPort,
    BasicController,
    BasicThruster,
    CapitalThruster,
    VectorThruster,
    CargoHull,
    LightHull,
    ReinforcedHull,
    TankHull,
    LanceTorpedo,
    Torpedo,
    PdcKineticTurret,
    PdcPierceTurret,
    PdcTwinKineticTurret,
    PdcTwinPierceTurret,
    RailgunLance,
    CargoIntake,
    MiningBeam,
    DockingPort,
}

const REFRESH_CARDS: [Variant; 18] = [
    Variant::BasicController,
    Variant::BasicThruster,
    Variant::CapitalThruster,
    Variant::VectorThruster,
    Variant::CargoHull,
    Variant::LightHull,
    Variant::ReinforcedHull,
    Variant::TankHull,
    Variant::LanceTorpedo,
    Variant::Torpedo,
    Variant::PdcKineticTurret,
    Variant::PdcPierceTurret,
    Variant::PdcTwinKineticTurret,
    Variant::PdcTwinPierceTurret,
    Variant::RailgunLance,
    Variant::CargoIntake,
    Variant::MiningBeam,
    Variant::DockingPort,
];

impl Variant {
    fn id(self) -> &'static str {
        match self {
            Self::HeavyRailgun => "base/heavy_railgun_section",
            Self::CapitalBulkhead => "base/capital_bulkhead_section",
            Self::TrussHull => "base/truss_hull_section",
            Self::SolarPanel => "base/solar_panel_section",
            Self::LongMiningBeam => "base/long_mining_beam_section",
            Self::WideIntake => "base/wide_intake_section",
            Self::DartTorpedo => "base/dart_torpedo_section",
            Self::ArmouredController => "base/armoured_controller_section",
            Self::WideDockingPort => "base/wide_docking_port_section",
            Self::BasicController => "base/basic_controller_section",
            Self::BasicThruster => "base/basic_thruster_section",
            Self::CapitalThruster => "base/capital_thruster_section",
            Self::VectorThruster => "base/vector_thruster_section",
            Self::CargoHull => "base/cargo_hull_section",
            Self::LightHull => "base/light_hull_section",
            Self::ReinforcedHull => "base/reinforced_hull_section",
            Self::TankHull => "base/tank_hull_section",
            Self::LanceTorpedo => "base/lance_torpedo_section",
            Self::Torpedo => "base/torpedo_section",
            Self::PdcKineticTurret => "base/pdc_kinetic_turret_section",
            Self::PdcPierceTurret => "base/pdc_pierce_turret_section",
            Self::PdcTwinKineticTurret => "base/pdc_twin_kinetic_turret_section",
            Self::PdcTwinPierceTurret => "base/pdc_twin_pierce_turret_section",
            Self::RailgunLance => "base/railgun_lance_section",
            Self::CargoIntake => "base/cargo_intake_section",
            Self::MiningBeam => "base/mining_beam_section",
            Self::DockingPort => "base/docking_port_section",
        }
    }

    #[cfg(feature = "debug")]
    fn shot(self, slot: usize) -> showcase::SectionShot {
        let (distance, path) = match self {
            Self::HeavyRailgun => (58.0, "catalog-heavy-railgun-section.png"),
            Self::CapitalBulkhead => (36.0, "catalog-capital-bulkhead-section.png"),
            Self::TrussHull => (32.0, "catalog-truss-hull-section.png"),
            Self::SolarPanel => (28.0, "catalog-solar-panel-section.png"),
            Self::LongMiningBeam => (34.0, "catalog-long-mining-beam-section.png"),
            Self::WideIntake => (62.0, "catalog-wide-intake-section.png"),
            Self::DartTorpedo => (46.0, "catalog-dart-torpedo-section.png"),
            Self::ArmouredController => (36.0, "catalog-armoured-controller-section.png"),
            Self::WideDockingPort => (36.0, "catalog-wide-docking-port-section.png"),
            Self::BasicController => (36.0, "catalog-basic-controller-section.png"),
            Self::BasicThruster => (36.0, "catalog-basic-thruster-section.png"),
            Self::CapitalThruster => (95.0, "catalog-capital-thruster-section.png"),
            Self::VectorThruster => (62.0, "catalog-vector-thruster-section.png"),
            Self::CargoHull => (36.0, "catalog-cargo-hull-section.png"),
            Self::LightHull => (36.0, "catalog-light-hull-section.png"),
            Self::ReinforcedHull => (36.0, "catalog-reinforced-hull-section.png"),
            Self::TankHull => (36.0, "catalog-tank-hull-section.png"),
            Self::LanceTorpedo => (46.0, "catalog-lance-torpedo-section.png"),
            Self::Torpedo => (46.0, "catalog-torpedo-section.png"),
            Self::PdcKineticTurret => (22.0, "catalog-pdc-kinetic-turret-section.png"),
            Self::PdcPierceTurret => (22.0, "catalog-pdc-pierce-turret-section.png"),
            Self::PdcTwinKineticTurret => (25.0, "catalog-pdc-twin-kinetic-turret-section.png"),
            Self::PdcTwinPierceTurret => (25.0, "catalog-pdc-twin-pierce-turret-section.png"),
            Self::RailgunLance => (58.0, "catalog-railgun-lance-section.png"),
            Self::CargoIntake => (62.0, "catalog-cargo-intake-section.png"),
            Self::MiningBeam => (34.0, "catalog-mining-beam-section.png"),
            Self::DockingPort => (36.0, "catalog-docking-port-section.png"),
        };
        let faces = match self {
            Self::BasicThruster | Self::VectorThruster | Self::CapitalThruster => {
                Vec3::new(0.55, 0.0, 1.0)
            }
            _ => Vec3::new(-0.65, 0.0, -1.0),
        };
        // The showcase rotates each subject around its own origin. Convert the
        // fixed bench position to the mount coordinates the camera helper uses.
        let mount = showcase::presenting_yaw(faces).inverse() * bench_position(slot).to_engine();
        showcase::SectionShot {
            mount,
            faces,
            distance: Meters(distance),
            path,
        }
    }
}

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let single = cli.variant.map(|variant| [variant]);
    let variants = if cli.refresh_cards {
        REFRESH_CARDS.as_slice()
    } else {
        single.as_ref().expect("clap requires a variant").as_slice()
    };
    let scene_variants = variants.to_vec();
    let mut app = AppBuilder::new()
        .with_game_plugins(move |app: &mut App| {
            // Disable cladding before the skin system can cover the section mesh.
            app.add_observer(|add: On<Add<ShipSkin>>, mut skins: Query<&mut ShipSkin>| {
                skins.get_mut(add.entity).expect("skin was added").0 = false;
            });
            let scene_variants = scene_variants.clone();
            app.add_systems(
                OnEnter(GameAssetsStates::Loaded),
                move |mut commands: Commands, assets: Res<GameAssets>| {
                    commands.trigger(LoadScenario::strict(section_scene(
                        &assets,
                        &scene_variants,
                    )));
                },
            );
        })
        .build();

    #[cfg(feature = "debug")]
    {
        app.add_systems(
            Startup,
            (force_capture_resolution, hide_dev_overlays, hide_hud),
        );
        app.add_systems(Update, freeze_bodies.run_if(capturing));
        app.add_plugins(capture_script(variants));
    }

    app.run()
}

/// Keep the other subjects clear of the active camera and its lighting.
fn bench_position(slot: usize) -> Meters3 {
    Meters3::new(slot as f32 * 350.0, 0.0, 0.0)
}

fn section_scene(assets: &GameAssets, variants: &[Variant]) -> ScenarioConfig {
    let mut scenario = showcase::section_ship(assets);
    let actions = &mut scenario.events[0].actions;
    let EventActionConfig::SpawnScenarioObject(template) = &actions[0] else {
        panic!("the showcase must begin by spawning its ship");
    };
    let template = template.clone();
    actions.splice(
        0..1,
        variants.iter().enumerate().map(|(slot, variant)| {
            let mut object = template.clone();
            let ScenarioObjectKind::Spaceship(ship) = &mut object.kind else {
                panic!("the showcase must supply a ship");
            };
            object.base.id = format!("catalog_subject_{slot}");
            object.base.position = bench_position(slot);
            ship.design = ShipDesignSource::Inline(ShipDesign {
                sections: vec![SpaceshipSectionConfig {
                    id: "catalog_part".to_string(),
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    source: SectionSource::prototype(variant.id()),
                }],
                ..default()
            });
            EventActionConfig::SpawnScenarioObject(object)
        }),
    );
    scenario
}

#[cfg(feature = "debug")]
fn capture_script(
    variants: &[Variant],
) -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let count = variants.len();
    let mut script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("wait for the catalog sections and camera")
        .enter(GameStates::Loading)
        .until(and(
            scenario_is_built(),
            and(
                scenario_camera_present(),
                std::sync::Arc::new(move |world| {
                    world
                        .try_query_filtered::<Entity, With<SectionMarker>>()
                        .is_some_and(|mut sections| sections.iter(world).count() == count)
                }),
            ),
        ))
        .deadline(STEP_DEADLINE_SECS)
        .add();

    for (slot, &variant) in variants.iter().enumerate() {
        let shot = variant.shot(slot);
        let path = shot.path;
        script = script
            .step(format!("frame {path}"))
            .on_enter(move |world| showcase::present_section(world, &shot))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("capture {path}"))
            .on_enter(move |world| shoot(world, path))
            .until(shot_written(path))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
    }
    script
}
