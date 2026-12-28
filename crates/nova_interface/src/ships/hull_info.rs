//! A Ships row's Info button: the ship's hull shown in the Hull pane's view.
//!
//! On the controlled ship, Info opens the Hull pane on it as the Hull tab
//! does, to edit. On any other live ship, a fleet or station ship, a parked
//! hull or an offer, Info sets [`HullViewSubject`] to that hull and switches
//! to the Hull pane, which then draws its sections in place of the player
//! ship's: right-drag turns it, the wheel zooms, and a click selects a
//! section to show its name and condition. Control stays where it is. The
//! Hull pane takes no edit while Info is the subject (see
//! [`HullViewSubject`]). A header over the Hull panel holds the ship's line
//! and Close, which goes back to the Ships pane. Leaving the Hull pane by any
//! way ends Info, so the Hull tab shows the controlled hull again.
//!
//! Touch this module when changing what Info shows or how it closes.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ui::{
    prelude::{button, control_row, text, TextRole},
    widget::{ButtonCueType, ButtonSpec},
};

use crate::{
    hull::{HullPanelMarker, HullSubjectType, HullViewSubject},
    pane::{interface_shown, InterfacePaneType, PaneLink},
    terminal::NovaOsCloseTransition,
};

/// The name of the header's Close button.
pub const HULL_INFO_CLOSE: &str = "HullInfoClose";

/// The line of the hull Info shows, for the header over the Hull panel.
#[derive(Resource, Default, Debug)]
pub(crate) struct HullInfoLine(String);

/// The header Info puts over the Hull panel.
#[derive(Component)]
pub(crate) struct HullInfoHeader;

/// Spawn an Info button that shows `subject` in the Hull pane: the
/// controlled hull, or another hull read-only under a header of `line`.
pub(crate) fn spawn_hull_info_button(
    row: &mut ChildSpawnerCommands,
    name: String,
    subject: HullSubjectType,
    line: String,
) {
    row.spawn((
        Name::new(name),
        PaneLink(InterfacePaneType::Hull),
        button(ButtonSpec::control("Info")),
    ))
    .observe(
        move |_activate: On<Activate>,
              mut shown_subject: ResMut<HullViewSubject>,
              mut shown: ResMut<HullInfoLine>,
              mut pane: ResMut<InterfacePaneType>| {
            shown_subject.0 = subject;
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
/// hull no longer exists: the view goes back to the controlled hull.
pub(crate) fn end_hull_info(
    pause: Res<State<PauseStates>>,
    close: Res<NovaOsCloseTransition>,
    pane: Res<InterfacePaneType>,
    mut subject: ResMut<HullViewSubject>,
    q_hulls: Query<(), With<SpaceshipRootMarker>>,
) {
    let HullSubjectType::Info(hull) = subject.0 else {
        return;
    };
    let shown = interface_shown(&pause, &close) && *pane == InterfacePaneType::Hull;
    if !shown || !q_hulls.contains(hull) {
        *subject = HullViewSubject::default();
    }
}

/// Keep the header over the Hull panel while Info shows a hull: the ship's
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
