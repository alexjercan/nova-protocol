//! perf_web: THE WASM APP `probe run --platform web` measures - not a CLI.
//!
//! This bin is the browser-side half of the web capture: `perf.html`
//! declares `data-bin="perf_web"`, `probe run <scenario> --platform web`
//! trunk-builds that page (always `--release`), serves it, drives headless
//! Chromium at it, and scrapes the capture summary from the console
//! (`nova perf: label=...` - the browser has no filesystem to write a CSV).
//! DELETING THIS BIN DELETES THE WEB CAPTURE. It is neither retired nor a
//! CLI, whatever its name in `[[bin]]` suggests.
//!
//! It boots the real game app, loads a named shipped scenario and hands the
//! running app to the frame-time capture. Its config comes
//! from the cross-platform perf-param source ([`probe_param`]: the URL query
//! string on wasm, `NOVA_PROBE_*` env vars on native), so Trunk can build it
//! into the wasm bundle and a headless browser can drive it by URL. No
//! `debug` feature needed (the harness lives in this crate, `nova_probe`,
//! not `nova_debug`).
//!
//! Query/env params (all optional): `scenario` (defaults to the base bundle's
//! Basic Training entry), `quality` (low|medium|high),
//! `combat` (present = drive a combat burst), plus the capture knobs the plugin
//! reads (`warmup`, `frames`, `label`, `res`; `perf` arms it on web).

use bevy::prelude::*;
use nova_core::prelude::*;
use nova_probe::prelude::*;

fn main() {
    let scenario = probe_param("scenario");
    let mut app = AppBuilder::new()
        .with_game_plugins(move |app: &mut App| {
            // A measurement run pins every setting at its default. `from_env`
            // cannot decide this on the web - `var_os` is always `None` there,
            // so the store would be live - and a blob left in this origin's
            // localStorage by an earlier run would then load over the
            // `?quality=` this capture was asked for.
            app.add_plugins(SettingsStorePlugin {
                access: SettingsStoreAccess::Inert,
                root: None,
            });
            let requested = scenario.clone();
            app.add_systems(
                OnEnter(GameAssetsStates::Loaded),
                move |mut commands: Commands,
                      scenarios: Res<GameScenarios>,
                      training: Option<Res<TrainingStart>>| {
                    let id = requested.as_deref().or_else(|| {
                        training.as_ref().and_then(|start| start.0.as_deref())
                    });
                    let Some(id) = id else {
                        error!("perf_web: no scenario requested and base declares no Basic Training entry");
                        return;
                    };
                    match scenarios.get(id).cloned() {
                        Some(config) => commands.trigger(LoadScenario::strict(config)),
                        // A browser panic is a dead canvas; log and let the
                        // capture time out visibly instead.
                        None => error!("perf_web: scenario '{id}' not found in GameScenarios"),
                    }
                },
            );
        })
        .build();

    if let Some(quality) = probe_param("quality").and_then(parse_quality) {
        app.insert_resource(GraphicsBudget::for_quality(quality));
    }

    let capture = if probe_param("combat").is_some() {
        nova_frametime().drive(combat_burst_driver)
    } else {
        nova_frametime()
    };
    app.add_plugins(capture);

    app.run();
}

/// Map a `low|medium|high` value onto the preset; unknown values keep the
/// default High.
fn parse_quality(value: String) -> Option<GraphicsQuality> {
    match value.to_ascii_lowercase().as_str() {
        "low" => Some(GraphicsQuality::Low),
        "medium" => Some(GraphicsQuality::Medium),
        "high" => Some(GraphicsQuality::High),
        _ => None,
    }
}
