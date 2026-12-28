//! The Comms pane's block of the player view ([`crate::observe`]), read off
//! the rows the pane last drew, never off the feed.

use bevy::prelude::*;

use super::{objectives::ObjectivesRuntime, CommsRuntime};
use crate::observe::{CommsLineView, CommsPaneView};

/// The Comms pane as last built; `None` until the pane built its list.
pub(crate) fn observe_comms(world: &World) -> Option<CommsPaneView> {
    let runtime = world.get_resource::<CommsRuntime>()?;
    runtime.body?;
    let objectives = world.get_resource::<ObjectivesRuntime>()?;
    Some(CommsPaneView {
        objectives: objectives.open.clone(),
        completed: objectives.completed.clone(),
        lines: runtime
            .drawn
            .iter()
            .map(|line| CommsLineView {
                speaker: line.speaker.clone(),
                text: line.text.clone(),
            })
            .collect(),
    })
}
