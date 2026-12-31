//! The top-third cinematic intro title card: the story's name, the title, the
//! date and a short note, between two dark bars, during opening cinematics.
//!
//! Data path: a scenario's `CinematicTitle` action posts a card, and the
//! event-world sync (nova_scenario) writes [`CinematicTitle`] here with the
//! card's age on the scenario's own pause-frozen clock. The card sits at the
//! top third of the screen (never colliding with the bottom dialogue box),
//! moves in, holds for its authored seconds, and fades out.
//!
//! Untagged by `HudTier`, so the player's own HUD toggle cannot delete a shot's
//! title while the shot keeps running.

use bevy::{prelude::*, ui::UiScale, window::PrimaryWindow};
use nova_sound::prelude::{PlaySound, SoundBank, SoundCategoryType, UiSfx};
use nova_ui::prelude::*;

use crate::prelude::HudKeepOutPanel;

/// The `CinematicTitle` resource, its card and the corner it sits in.
pub mod prelude {
    pub use super::{CinematicTitle, ScreenCorner, TitleCard};
}

/// Which corner of the screen a card is authored for (kept for scenario
/// compatibility; the top-third intro band always anchors to the top third so
/// it never collides with the bottom dialogue box).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenCorner {
    /// Under the status bar, above everything else. The default free corner.
    #[default]
    TopLeft,
    /// Opposite the status bar's version stamp.
    TopRight,
    /// Beside the dialogue box - free only in a scene with no dialogue.
    BottomLeft,
    /// Free unless a scene has put something there.
    BottomRight,
}

/// One posted title card, as the HUD needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleCard {
    /// Authored corner (retained on the scenario schema).
    pub corner: ScreenCorner,
    /// The story the scene belongs to, in small capitals over the title.
    /// Empty draws no line.
    pub scene: String,
    /// The title / place, drawn largest.
    pub location: String,
    /// The line under the title. Empty draws no line.
    pub date: String,
    /// Optional short tip or context line. Empty draws no line.
    pub note: String,
    /// Seconds since the card was posted, on the scenario's pause-frozen
    /// clock: a card holds through a pause rather than bleeding away behind
    /// the menu.
    pub age: f32,
    /// The authored hold, fades included.
    pub seconds: f32,
}

/// The card on screen right now, or `None`.
///
/// Written every frame by nova_scenario's event-world sync. Lives here rather
/// than in the scenario crate because the HUD cannot depend on nova_scenario -
/// the same split `StoryFeed` and `GameObjectives` make.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CinematicTitle {
    /// The live card.
    pub card: Option<TitleCard>,
}

/// Marker for the top-third intro card's root: the dark bar and the words.
#[derive(Component, Debug)]
struct CinematicTitleMarker;

/// Marker for the root of the letterbox bar at the bottom. Its own root: the
/// message box and the skip prompt draw over it, and the words over the HUD.
#[derive(Component, Debug)]
struct CinematicTitleLowBar;

/// The black letterbox bar itself, which the skip prompt stands on.
#[derive(Component, Debug)]
pub(crate) struct LowBarStrip;

/// The letterbox bar as the last layout pass left it, for [`low_bar_top_px`].
pub(crate) type LaidOutLowBar<'w, 's> =
    Query<'w, 's, (&'static ComputedNode, &'static InheritedVisibility), With<LowBarStrip>>;

/// How far off the bottom of the screen the letterbox bar's top edge is, in
/// logical px. `None` with no bar on screen.
pub(crate) fn low_bar_top_px(q_bar: &LaidOutLowBar) -> Option<f32> {
    let height = q_bar
        .iter()
        .filter(|(_, visible)| visible.get())
        .map(|(node, _)| node.size().y * node.inverse_scale_factor)
        .fold(0.0_f32, f32::max);
    (height > 0.0).then_some(height)
}

/// Seconds the card takes to leave, at the end of its authored hold.
const CARD_FADE_OUT_SECS: f32 = 0.5;

/// The top-third cinematic intro title card.
pub struct CinematicTitlePlugin;

impl Plugin for CinematicTitlePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CinematicTitle>();
        app.add_systems(Startup, spawn_cinematic_title);
        app.add_systems(
            Update,
            (voice_cinematic_title, sync_cinematic_title).in_set(super::NovaHudSystems),
        );
    }
}

fn spawn_cinematic_title(mut commands: Commands) {
    let root = || {
        (
            Visibility::Hidden,
            CinematicEntrance::at(0.0),
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
            // The whole screen, and never in the way of a click.
            Pickable::IGNORE,
        )
    };
    commands.spawn((
        Name::new("CinematicTitleLowBar"),
        CinematicTitleLowBar,
        GlobalZIndex(HUD_BACK_Z),
        // Over the glow of a screen effect, which shares the layer.
        ZIndex(1),
        root(),
    ));
    commands.spawn((
        Name::new("CinematicTitleCard"),
        CinematicTitleMarker,
        root(),
    ));
}

/// How strongly the card draws at this point in its life: full, then out over
/// its last [`CARD_FADE_OUT_SECS`].
fn card_strength(age: f32, seconds: f32) -> f32 {
    1.0 - EaseType::In.at(1.0 - (seconds - age) / CARD_FADE_OUT_SECS)
}

/// Voice a newly posted intro card once.
fn voice_cinematic_title(
    mut commands: Commands,
    title: Res<CinematicTitle>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut last_voiced: Local<Option<(String, String)>>,
) {
    let Some(card) = title.card.as_ref() else {
        *last_voiced = None;
        return;
    };
    let key = (card.location.clone(), card.date.clone());
    if last_voiced.as_ref() == Some(&key) {
        return;
    }
    *last_voiced = Some(key);
    if let Some(bank) = bank.as_ref() {
        commands.trigger(PlaySound::ui(
            bank.get(UiSfx::ScenarioIntro),
            SoundCategoryType::Objective,
        ));
    }
}

/// Build the card on a new card, a new window size and a new theme, and give
/// its entrance the card's age.
#[expect(clippy::type_complexity, reason = "one query over the two roots")]
fn sync_cinematic_title(
    mut commands: Commands,
    title: Res<CinematicTitle>,
    theme: Res<ActiveUiTheme>,
    ui_scale: Option<Res<UiScale>>,
    q_window: Query<&Window, With<PrimaryWindow>>,
    mut built: Local<Option<([String; 4], CinematicScale)>>,
    mut q_root: Query<
        (
            Entity,
            Has<CinematicTitleLowBar>,
            &mut Visibility,
            &mut CinematicEntrance,
        ),
        Or<(With<CinematicTitleMarker>, With<CinematicTitleLowBar>)>,
    >,
) {
    let card = title
        .card
        .as_ref()
        .map(|card| (card, card_strength(card.age, card.seconds)))
        .filter(|(_, strength)| *strength > 0.0);
    let Some((card, strength)) = card else {
        for (_, _, mut visibility, _) in &mut q_root {
            visibility.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    let scale = CinematicScale::of(q_window.iter().next(), ui_scale.as_deref());
    let wanted = (
        [&card.scene, &card.location, &card.date, &card.note].map(String::clone),
        scale,
    );
    let rebuild = theme.is_changed() || built.as_ref() != Some(&wanted);
    for (root, low, mut visibility, mut entrance) in &mut q_root {
        visibility.set_if_neq(Visibility::Inherited);
        entrance.age = card.age;
        entrance.opacity = strength;
        if !rebuild {
            continue;
        }
        commands
            .entity(root)
            .despawn_related::<Children>()
            .with_children(|root| {
                if low {
                    root.spawn((
                        LowBarStrip,
                        cinematic_bar(CinematicBarType::BottomLetterbox, &scale),
                        EntrancePart::new(0.0, 0.5, EaseType::Out).from(px(0), percent(130)),
                    ));
                } else {
                    spawn_card(root, card, &theme, &scale);
                }
            });
    }
    if rebuild {
        *built = Some(wanted);
    }
}

fn spawn_card(
    root: &mut ChildSpawnerCommands,
    card: &TitleCard,
    theme: &ActiveUiTheme,
    scale: &CinematicScale,
) {
    root.spawn((
        HudKeepOutPanel,
        cinematic_bar(CinematicBarType::TopThird, scale),
        EntrancePart::new(0.0, 0.5, EaseType::Out).from(px(0), percent(-101)),
    ));
    let (window, column) = cinematic_words(scale, theme.color(UiColorType::Nav), true);
    root.spawn((
        window,
        EntrancePart::new(0.35, 0.5, EaseType::Settle)
            .from(scale.px(-20.0), px(0))
            .wipe(cinematic_wipe_width(&card.location, scale)),
    ))
    .with_children(|window| {
        window.spawn(column).with_children(|column| {
            if !card.scene.is_empty() {
                column.spawn(cinematic_line(
                    CinematicLineType::Eyebrow,
                    &card.scene,
                    theme.color(UiColorType::TextSecondary),
                    scale,
                ));
            }
            column.spawn(cinematic_line(
                CinematicLineType::Title,
                &card.location,
                theme.color(UiColorType::Text),
                scale,
            ));
            for (line, text) in [
                (CinematicLineType::Message, &card.date),
                (CinematicLineType::Tip, &card.note),
            ] {
                if !text.is_empty() {
                    column.spawn((
                        cinematic_line(line, text, theme.color(UiColorType::TextBody), scale),
                        EntrancePart::new(0.75, 0.35, EaseType::Settle)
                            .from(px(0), scale.px(12.0))
                            .fade(),
                    ));
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::screen_glow::{spawn_screen_glow, ScreenGlowMarker};

    #[test]
    fn both_bars_of_an_intro_card_draw_over_the_glow_of_a_screen_effect() {
        fn layer<M: Component>(world: &mut World) -> (i32, i32) {
            let (global, local) = world
                .query_filtered::<(Option<&GlobalZIndex>, Option<&ZIndex>), With<M>>()
                .single(world)
                .unwrap();
            (global.map_or(0, |z| z.0), local.map_or(0, |z| z.0))
        }
        let mut world = World::new();
        world.run_system_once(spawn_cinematic_title).unwrap();
        world.run_system_once(spawn_screen_glow).unwrap();
        let glow = layer::<ScreenGlowMarker>(&mut world);
        assert!(layer::<CinematicTitleLowBar>(&mut world) > glow);
        assert!(layer::<CinematicTitleMarker>(&mut world) > glow);
    }

    #[test]
    fn a_card_holds_at_full_strength_and_fades_out_at_its_end() {
        assert_eq!(card_strength(0.0, 4.0), 1.0);
        assert_eq!(card_strength(3.5, 4.0), 1.0);
        let leaving = card_strength(3.75, 4.0);
        assert!(leaving > 0.0 && leaving < 1.0);
        assert_eq!(card_strength(4.0, 4.0), 0.0);
    }
}
