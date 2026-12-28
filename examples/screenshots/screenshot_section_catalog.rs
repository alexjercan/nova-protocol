//! Capture the nine remaining catalog variants with the section showcase rig.

#[path = "shared/showcase.rs"]
mod showcase;

use bevy::prelude::*;
use clap::{Parser, ValueEnum};
use nova_protocol::prelude::*;

#[derive(Parser)]
struct Cli {
    #[arg(value_enum)]
    variant: Variant,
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
}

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
        }
    }

    #[cfg(feature = "debug")]
    fn shot(self) -> showcase::SectionShot {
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
        };
        showcase::SectionShot {
            mount: Vec3::ZERO,
            faces: Vec3::new(-0.65, 0.0, -1.0),
            distance: Meters(distance),
            path,
        }
    }
}

fn main() -> bevy::app::AppExit {
    let variant = Cli::parse().variant;
    let mut app = AppBuilder::new()
        .with_game_plugins(move |app: &mut App| {
            // Disable cladding before the skin system can cover the section mesh.
            app.add_observer(|add: On<Add<ShipSkin>>, mut skins: Query<&mut ShipSkin>| {
                skins.get_mut(add.entity).expect("skin was added").0 = false;
            });
            app.add_systems(
                OnEnter(GameAssetsStates::Loaded),
                move |mut commands: Commands, assets: Res<GameAssets>| {
                    commands.trigger(LoadScenario::strict(section_scene(&assets, variant)));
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
        app.add_plugins(capture_script(variant.shot()));
    }

    app.run()
}

fn section_scene(assets: &GameAssets, variant: Variant) -> ScenarioConfig {
    let mut scenario = showcase::section_ship(assets);
    let EventActionConfig::SpawnScenarioObject(object) = &mut scenario.events[0].actions[0] else {
        panic!("the showcase must begin by spawning its ship");
    };
    let ScenarioObjectKind::Spaceship(ship) = &mut object.kind else {
        panic!("the showcase must supply a ship");
    };
    ship.design = ShipDesignSource::Inline(ShipDesign {
        sections: vec![SpaceshipSectionConfig {
            id: "catalog_part".to_string(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype(variant.id()),
        }],
        ..default()
    });
    scenario
}

#[cfg(feature = "debug")]
fn capture_script(
    shot: showcase::SectionShot,
) -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let path = shot.path;
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("wait for the catalog section and camera")
        .enter(GameStates::Loading)
        .until(and(
            scenario_is_built(),
            and(
                scenario_camera_present(),
                any_entity::<With<SectionMarker>>(),
            ),
        ))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("frame the section under the showcase lights")
        .on_enter(move |world| showcase::present_section(world, &shot))
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("capture the catalog section")
        .on_enter(move |world| shoot(world, path))
        .until(shot_written(path))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}
