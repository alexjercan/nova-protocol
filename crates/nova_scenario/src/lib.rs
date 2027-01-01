//! `nova_scenario` is the scenario and modding ENGINE: it turns authored
//! content (RON scenarios and their mod bundles) into running missions.
//! `NovaScenarioPlugin` wires it up, and the modules are the vocabulary a
//! scenario is built from - `events` (what happened), `filters` (which
//! entities and conditions), `actions` (what to do), `variables` (scenario
//! state), `objects` (spawnable scenario entities), `world` (the
//! `NovaEventWorld` holding live scenario state), `loader` (parse + register
//! bundles), and `lint` (the author-time content checks the `content` CLI
//! runs). This crate is the runtime; the authoring grammar is documented in
//! the scenario-system wiki.
//!
//! `render_scale` is the exception - not vocabulary, but the Low-preset
//! resolution lever. It lives here because it retargets the
//! [`ScenarioCameraMarker`](loader::prelude::ScenarioCameraMarker) cameras this
//! crate spawns, and nova_gameplay - which owns the render POLICY
//! (`GraphicsBudget::render_scale`) - must not depend on nova_scenario. The
//! split is deliberate: the tier picks the fraction, the scenario view applies
//! it.
#![warn(missing_docs)]

/// What a handler does when it fires: the action config vocabulary.
pub mod actions;
/// What a handler reacts to: the [`events::EventConfig`] trigger enum.
pub mod events;
/// Which entities and conditions gate a handler: the filter config vocabulary.
pub mod filters;
pub mod lint;
/// Parse, register, and load/unload scenario bundles at runtime.
pub mod loader;
pub mod marks;
/// The player's mining beam and the ore canisters it drops.
pub mod mining;
/// Background music: the track catalog, the context rule and the director.
pub mod music;
/// What an authored string in a config names.
pub mod names;
/// Spawnable scenario entities (asteroids, ships, beacons, planets, lights).
pub mod objects;
/// Typed read-only scenario queries and continuously sampled watches.
pub mod queries;
pub mod render_scale;
/// The scenario state a world save carries and a resumed load restores.
pub mod resume;
mod ship_scan;
/// The text form of the variables grammar.
pub mod syntax;
/// Driving a rig's scenario to live, for tests in this crate and the crates
/// whose content walks the same pipeline.
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
/// Typed scenario variables and the small expression tree over them.
pub mod variables;
/// The [`world::NovaEventWorld`] resource holding live scenario state.
pub mod world;
/// The canisters a destroyed ship or section leaves.
pub mod wreck_cargo;

/// Glob-import surface: `use nova_scenario::prelude::*` re-exports the public
/// API of the scenario engine (the module preludes plus [`NovaScenarioPlugin`]).
pub mod prelude {
    pub use super::{
        actions::prelude::*, events::prelude::*, filters::prelude::*, lint::prelude::*,
        loader::prelude::*, marks::prelude::*, mining::prelude::*, music::prelude::*,
        names::prelude::*, objects::prelude::*, queries::prelude::*, render_scale::prelude::*,
        resume::prelude::*, syntax::prelude::*, variables::prelude::*, world::prelude::*,
        wreck_cargo::prelude::*, NovaScenarioPlugin,
    };
}

use bevy::prelude::*;
use nova_events::prelude::*;

/// A plugin that handles Game Events.
pub struct NovaScenarioPlugin {
    /// Whether a window/GPU is present; gates the render-scale lever, which is
    /// skipped on a headless rig with no scenario view to downscale, and the
    /// glTF warm-up, which would load art a headless rig never draws.
    pub render: bool,
}

impl Plugin for NovaScenarioPlugin {
    fn build(&self, app: &mut App) {
        trace!("NovaEventsPlugin: build");

        app.add_plugins(GameEventsPlugin::<world::NovaEventWorld>::default());
        app.add_plugins(loader::ScenarioLoaderPlugin {
            render: self.render,
        });
        app.add_plugins(objects::ScenarioObjectsPlugin {
            render: self.render,
        });
        app.add_plugins(mining::MiningPlugin {
            render: self.render,
        });
        app.add_plugins(ship_scan::ShipScanPlugin {
            render: self.render,
        });
        app.add_plugins(wreck_cargo::WreckCargoPlugin);
        app.add_plugins(music::MusicDirectorPlugin);

        // The render-scale lever only means anything with a window/GPU; a
        // headless rig (render == false) has no scenario view to downscale.
        if self.render {
            app.add_plugins(render_scale::RenderScalePlugin);
        }
    }
}
