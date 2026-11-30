//! An offer's Info button: the worker for hire shown in the Hull pane's
//! view, read-only.
//!
//! Info sets [`HullViewSubject`] to the offer's hull and switches to the Hull
//! pane, which then draws that hull's sections in place of the player
//! ship's: right-drag turns it, the wheel zooms, and a click selects a
//! section to show its name and condition. The Hull pane takes no edit while
//! Info is the subject (see [`HullViewSubject`]). A header over the Hull panel
//! holds the offer's line and Close, which goes back to the Ships pane.
//! Leaving the Hull pane by any way ends Info, so the Hull tab shows the
//! player ship again, or the station whose helm the player holds.
//!
//! Touch this module when changing what Info shows or how it closes.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ship::prelude::StationHelm;
use nova_ui::{
    prelude::{button, control_row, text, TextRole},
    widget::{ButtonCueType, ButtonSpec},
};

use crate::{
    hull::{HullPanelMarker, HullSubjectType, HullViewSubject},
    pane::{interface_shown, InterfacePaneType},
    terminal::NovaOsCloseTransition,
};

/// The name of the header's Close button.
pub const HULL_INFO_CLOSE: &str = "HullInfoClose";

/// The offer line of the hull Info shows, for the header over the Hull panel.
#[derive(Resource, Default, Debug)]
pub(crate) struct HullInfoLine(String);

/// The header Info puts over the Hull panel.
#[derive(Component)]
pub(crate) struct HullInfoHeader;

/// Spawn an offer's Info button for `hull`, whose offer reads `line`.
pub(crate) fn spawn_hull_info_button(
    row: &mut ChildSpawnerCommands,
    name: String,
    hull: Entity,
    line: String,
) {
    row.spawn((Name::new(name), button(ButtonSpec::control("Info"))))
        .observe(
            move |_activate: On<Activate>,
                  mut subject: ResMut<HullViewSubject>,
                  mut shown: ResMut<HullInfoLine>,
                  mut pane: ResMut<InterfacePaneType>| {
                subject.0 = HullSubjectType::Info(hull);
                shown.0.clone_from(&line);
                *pane = InterfacePaneType::Hull;
            },
        );
}

/// Leave the hull Info for the Ships pane. The header's Close and Escape run
/// this; [`end_hull_info`] then ends the Info subject.
pub(crate) fn close_hull_info(pane: &mut InterfacePaneType) {
    *pane = InterfacePaneType::Ships;
}

/// End the Info subject once the Hull pane is not on screen, or once its
/// hull no longer exists: the view goes back to the helm's subject.
pub(crate) fn end_hull_info(
    pause: Res<State<PauseStates>>,
    close: Res<NovaOsCloseTransition>,
    pane: Res<InterfacePaneType>,
    helm: Res<StationHelm>,
    mut subject: ResMut<HullViewSubject>,
    q_hulls: Query<(), With<SpaceshipRootMarker>>,
) {
    let HullSubjectType::Info(hull) = subject.0 else {
        return;
    };
    let shown = interface_shown(&pause, &close) && *pane == InterfacePaneType::Hull;
    if !shown || !q_hulls.contains(hull) {
        *subject = HullViewSubject::of_helm(&helm);
    }
}

/// Keep the header over the Hull panel while Info shows a hull: the offer's
/// line and Close.
pub(crate) fn sync_hull_info_header(
    mut commands: Commands,
    subject: Res<HullViewSubject>,
    shown: Res<HullInfoLine>,
    q_panel: Query<Entity, With<HullPanelMarker>>,
    q_header: Query<Entity, With<HullInfoHeader>>,
) {
    let wanted = matches!(subject.0, HullSubjectType::Info(_));
    if !wanted {
        for header in &q_header {
            commands.entity(header).despawn();
        }
        return;
    }
    let Ok(panel) = q_panel.single() else {
        return;
    };
    if !q_header.is_empty() {
        return;
    }
    let header = commands
        .spawn((
            HullInfoHeader,
            Name::new("HullInfoHeader"),
            Node {
                flex_wrap: FlexWrap::Wrap,
                ..control_row(JustifyContent::SpaceBetween)
            },
        ))
        .with_children(|header| {
            header.spawn(text(&shown.0, TextRole::Value));
            header
                .spawn((
                    Name::new(HULL_INFO_CLOSE),
                    button(ButtonSpec::control("Close")),
                    ButtonCueType::Back,
                ))
                .observe(
                    |_activate: On<Activate>, mut pane: ResMut<InterfacePaneType>| {
                        close_hull_info(&mut pane);
                    },
                );
        })
        .id();
    commands.entity(panel).insert_children(0, &[header]);
}
