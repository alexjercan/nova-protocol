//! The Map pane's block of the player view ([`crate::observe`]), read off
//! what the pane last showed ([`MapRuntime`]'s `controls`, `built` and
//! `foot`), never off the world: the view and its overlay controls, the
//! detail panel for the player's own pick and the panel foot. The contacts
//! list and their codes are the player view's `contacts`; this block does
//! not repeat them.
//!
//! The pick reads as the panel prints it: its head, key values, held job
//! and a Sectors cell's charted stations and held jobs. No entity, station
//! id or figure the panel does not print appears, and the image well's
//! picture does not.
//!
//! Touch this module when the Map pane draws a new overlay control, detail
//! row or foot verb.

use bevy::prelude::*;

use super::{
    layer_words, MapRuntime, GOTO_VERB, MAP_CANCEL, MAP_GOTO, MAP_LAYER_STEPS, MAP_REFRAME,
    MAP_VIEW_OPTIONS, STOP_VERB,
};
use crate::observe::{MapLayerView, MapPaneView, OptionView, VerbView};

/// The Map pane as last shown; `None` until the pane built its detail
/// body.
pub(crate) fn observe_map(world: &World) -> Option<MapPaneView> {
    let runtime = world.get_resource::<MapRuntime>()?;
    if !runtime.active {
        return None;
    }
    let (_, pick) = runtime.built.as_ref()?;
    let controls = runtime.controls;
    let [(_, _, _, down), (_, _, _, up)] = MAP_LAYER_STEPS;
    let foot = &runtime.foot;
    Some(MapPaneView {
        view: MAP_VIEW_OPTIONS[usize::from(runtime.chart)].1,
        switch: if controls.switch {
            MAP_VIEW_OPTIONS
                .iter()
                .map(|(sectors, label, name)| OptionView {
                    label: (*label).to_string(),
                    button: (*name).to_string(),
                    selected: *sectors == runtime.chart,
                })
                .collect()
        } else {
            Vec::new()
        },
        reframe: MAP_REFRAME.to_string(),
        layer: controls.layer.map(|layer| MapLayerView {
            layer: layer_words(layer),
            down: down.to_string(),
            up: up.to_string(),
        }),
        detail: pick.as_ref().map(super::PickView::observe),
        destination: (!foot.destination.is_empty()).then(|| foot.destination.clone()),
        verbs: [
            (STOP_VERB, MAP_CANCEL, &foot.stop),
            (GOTO_VERB, MAP_GOTO, &foot.goto),
        ]
        .into_iter()
        .filter_map(|(verb, button, gate)| {
            VerbView::gated(verb, button.to_string(), gate, String::new())
        })
        .collect(),
    })
}
