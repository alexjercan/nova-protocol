//! A warning for the largest detection timer directed at the player.

use bevy::prelude::*;
use nova_gameplay::prelude::PlayerSpaceshipMarker;
use nova_ship::prelude::AIDetection;
use nova_ui::{
    theme::UiColorType,
    widget::{metrics, ThemedFill, ThemedText, UiText},
};

use super::{HudContextGate, HudTier, NovaHudSystems};

#[derive(Component)]
struct DetectionWarning;

pub(crate) struct DetectionWarningPlugin;

impl Plugin for DetectionWarningPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_warning);
        app.add_systems(Update, update_warning.in_set(NovaHudSystems));
    }
}

fn spawn_warning(mut commands: Commands) {
    commands
        .spawn((
            Name::new("DetectionWarningHUD"),
            HudTier::Instrument,
            HudContextGate(false),
            Visibility::Hidden,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                top: px(metrics::GAP_XL),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_child((
            DetectionWarning,
            Pickable::IGNORE,
            Node {
                padding: UiRect::axes(px(metrics::GAP_L), px(metrics::GAP_S)),
                ..default()
            },
            BackgroundColor(Color::NONE),
            ThemedFill::new(UiColorType::Surface),
            UiText,
            Text::default(),
            TextFont::from_font_size(18.0),
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::Accent),
        ));
}

fn update_warning(
    q_player: Query<Entity, With<PlayerSpaceshipMarker>>,
    q_detection: Query<&AIDetection>,
    mut q_text: Query<(&ChildOf, &mut Text), With<DetectionWarning>>,
    mut q_gate: Query<&mut HudContextGate>,
    mut shown: Local<u8>,
) {
    let progress = q_player.single().ok().map_or(0.0, |player| {
        q_detection
            .iter()
            .map(|detection| detection.progress_for(player))
            .fold(0.0, f32::max)
    });
    let Ok((parent, mut text)) = q_text.single_mut() else {
        return;
    };
    if let Ok(mut gate) = q_gate.get_mut(parent.parent()) {
        gate.set_if_neq(HudContextGate(progress > 0.0));
    }
    if progress <= 0.0 {
        return;
    }
    let percent = if progress >= 1.0 {
        100
    } else {
        (progress * 100.0).ceil().clamp(1.0, 99.0) as u8
    };
    if *shown != percent {
        *shown = percent;
        text.0 = if percent == 100 {
            "DETECTED".to_string()
        } else {
            format!("DETECTION {percent}%")
        };
    }
}
