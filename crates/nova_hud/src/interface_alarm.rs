//! The red strip over the TAB interface while the ship behind it is in danger.
//!
//! The world can go on while the interface is open
//! ([`InterfaceTimeType::Runs`]), and the interface covers the flight view. So
//! weapon fire that hits the player's ship and a torpedo that comes for it
//! raise this strip along the top edge of the screen, with the key that closes
//! the interface. It goes when the danger does.
//!
//! [`InterfaceTimeType::Runs`]: nova_gameplay::prelude::InterfaceTimeType::Runs

use bevy::prelude::*;
use nova_gameplay::{prelude::*, GameStates, PauseStates};
use nova_input::prelude::{InputBindings, InputDeviceType};
use nova_ship::prelude::*;
use nova_sound::prelude::{PlaySound, SoundBank, SoundCategoryType, UiSfx};
use nova_ui::{
    theme::UiColorType,
    widget::{key_chip, metrics, KeyChipLabel, ThemedFill, ThemedText, UiText},
};

use super::{
    edge_indicators::HostileTorpedoes, HudInterfaceExempt, HudSelfDrivenVisibility, HudTier,
};

/// How long after the last hit the ship still counts as under fire.
const UNDER_FIRE_SECS: f32 = 4.0;

const STRIP_FONT_PX: f32 = 18.0;

/// Seconds of danger left from the last weapon hit on the player's ship.
#[derive(Resource, Debug, Default)]
pub(crate) struct UnderFire(f32);

/// What threatens the ship behind the interface, the worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DangerType {
    Torpedo,
    Fire,
}

impl DangerType {
    fn text(self) -> &'static str {
        match self {
            Self::Torpedo => "TORPEDO INCOMING",
            Self::Fire => "SHIP UNDER FIRE",
        }
    }
}

/// The strip's root.
#[derive(Component)]
struct InterfaceAlarmMarker;

/// The strip's words.
#[derive(Component)]
struct InterfaceAlarmText;

pub(crate) struct InterfaceAlarmPlugin;

impl Plugin for InterfaceAlarmPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UnderFire>();
        app.add_observer(feel_a_hit);
        app.add_systems(Startup, spawn_interface_alarm);
        app.add_systems(OnExit(GameStates::Playing), forget_the_hits);
        app.add_systems(
            Update,
            show_the_danger
                .run_if(resource_exists::<State<PauseStates>>)
                .in_set(super::NovaHudSystems),
        );
    }
}

fn spawn_interface_alarm(mut commands: Commands) {
    commands
        .spawn((
            Name::new("InterfaceAlarmHUD"),
            InterfaceAlarmMarker,
            HudTier::Chrome,
            HudSelfDrivenVisibility,
            HudInterfaceExempt,
            GlobalZIndex::default(),
            Visibility::Hidden,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|edge| {
            edge.spawn((
                Pickable::IGNORE,
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(metrics::GAP_L),
                    padding: UiRect::axes(px(metrics::GAP_XL), px(metrics::GAP_S)),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                ThemedFill::new(UiColorType::Danger),
            ))
            .with_children(|strip| {
                strip.spawn((
                    InterfaceAlarmText,
                    Pickable::IGNORE,
                    UiText,
                    Text::default(),
                    TextFont::from_font_size(STRIP_FONT_PX),
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::TextInverse),
                ));
                // The chip's own ink is made for a dark ground.
                strip
                    .spawn((
                        Pickable::IGNORE,
                        Node::default(),
                        BackgroundColor(Color::NONE),
                        ThemedFill::new(UiColorType::TextInverse),
                    ))
                    .with_child((Pickable::IGNORE, key_chip("")));
                strip.spawn((
                    Pickable::IGNORE,
                    UiText,
                    Text::new("FLY"),
                    TextFont::from_font_size(STRIP_FONT_PX),
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::TextInverse),
                ));
            });
        });
}

/// Weapon fire of another ship on the player's hull starts the danger again.
/// A ram, a scrape and the ship's own round do not: nobody is shooting.
fn feel_a_hit(
    damage: On<HealthApplyDamage>,
    q_owner: Query<&ProjectileOwner>,
    q_allegiance: Query<&Allegiance>,
    q_parent: Query<&ChildOf>,
    q_ship_root: Query<(), With<SpaceshipRootMarker>>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut under_fire: ResMut<UnderFire>,
) {
    if damage.entity != damage.original_event_target() {
        return;
    }
    let Some(source) = damage.source else {
        return;
    };
    let hit = damage.entity;
    let Some(victim) = std::iter::once(hit)
        .chain(q_parent.iter_ancestors(hit))
        .find(|entity| q_ship_root.contains(*entity))
        .filter(|ship| q_player.contains(*ship))
    else {
        return;
    };
    let attacker =
        resolve_damage_attacker(source, &q_owner, &q_allegiance, &q_parent, &q_ship_root);
    if attacker.weapon && attacker.ship != Some(victim) {
        under_fire.0 = UNDER_FIRE_SECS;
    }
}

fn forget_the_hits(mut under_fire: ResMut<UnderFire>) {
    under_fire.0 = 0.0;
}

/// Age the last hit, and show the worst danger while the interface covers a
/// world that runs.
#[expect(
    clippy::too_many_arguments,
    reason = "the danger's two sources, the state that shows it, and the strip's three parts"
)]
fn show_the_danger(
    time: Res<Time>,
    pause: Res<State<PauseStates>>,
    interface: Option<Res<InterfaceTimeType>>,
    torpedoes: HostileTorpedoes,
    mut under_fire: ResMut<UnderFire>,
    bindings: Option<Res<InputBindings>>,
    device: Option<Res<InputDeviceType>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
    mut shown: Local<Option<DangerType>>,
    mut q_strip: Query<(Entity, &mut Visibility), With<InterfaceAlarmMarker>>,
    q_children: Query<&Children>,
    mut q_text: Query<&mut Text, (With<InterfaceAlarmText>, Without<KeyChipLabel>)>,
    mut q_key: Query<&mut Text, With<KeyChipLabel>>,
) {
    if under_fire.0 > 0.0 {
        under_fire.0 = (under_fire.0 - time.delta_secs()).max(0.0);
    }
    let interface = interface.map_or_else(InterfaceTimeType::default, |interface| *interface);
    let covered = *pause.get() == PauseStates::Interface && pause.get().world_runs(interface);
    let danger = if !covered {
        None
    } else if !torpedoes.entities().is_empty() {
        Some(DangerType::Torpedo)
    } else {
        (under_fire.0 > 0.0).then_some(DangerType::Fire)
    };
    let Ok((strip, mut visibility)) = q_strip.single_mut() else {
        return;
    };
    visibility.set_if_neq(if danger.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    let was = std::mem::replace(&mut *shown, danger);
    let Some(danger) = danger else {
        return;
    };
    if was.is_none() {
        if let Some(bank) = bank {
            commands.trigger(PlaySound::ui(
                bank.get(UiSfx::HudNotice),
                SoundCategoryType::UiClick,
            ));
        }
    }
    for mut text in &mut q_text {
        if text.0 != danger.text() {
            text.0 = danger.text().to_string();
        }
    }
    let (Some(bindings), Some(device)) = (bindings, device) else {
        return;
    };
    let Some(key) = bindings
        .get("interface_toggle")
        .map(|action| action.hint_display(*device))
    else {
        return;
    };
    for part in q_children.iter_descendants(strip) {
        if let Ok(mut text) = q_key.get_mut(part) {
            if text.0 != key {
                text.0.clone_from(&key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;

    use super::*;

    fn alarm_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin));
        app.init_state::<GameStates>();
        app.init_state::<PauseStates>();
        app.init_resource::<InterfaceTimeType>();
        app.add_plugins(InterfaceAlarmPlugin);
        app.update();
        app
    }

    fn open(app: &mut App, state: PauseStates) {
        app.world_mut()
            .resource_mut::<NextState<PauseStates>>()
            .set(state);
        app.update();
    }

    fn says(app: &mut App) -> Option<String> {
        let world = app.world_mut();
        let shown = *world
            .query_filtered::<&Visibility, With<InterfaceAlarmMarker>>()
            .single(world)
            .expect("one strip");
        (shown == Visibility::Inherited).then(|| {
            world
                .query_filtered::<&Text, With<InterfaceAlarmText>>()
                .single(world)
                .expect("the strip has words")
                .0
                .clone()
        })
    }

    /// A round of `shooter` in a section of `ship`.
    fn shoot(app: &mut App, shooter: Entity, ship: Entity) {
        let world = app.world_mut();
        let section = world.spawn((ChildOf(ship), Health::new(100.0))).id();
        let round = world.spawn(ProjectileOwner(shooter)).id();
        world.trigger(HealthApplyDamage {
            entity: section,
            source: Some(round),
            amount: 1.0,
        });
        app.update();
    }

    #[test]
    fn a_hit_shows_over_the_interface_and_only_there() {
        let mut app = alarm_app();
        let player = app
            .world_mut()
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let enemy = app.world_mut().spawn(SpaceshipRootMarker).id();

        shoot(&mut app, enemy, player);
        assert_eq!(says(&mut app), None, "in flight the player sees the fire");

        open(&mut app, PauseStates::Interface);
        assert_eq!(says(&mut app).as_deref(), Some("SHIP UNDER FIRE"));

        open(&mut app, PauseStates::Unpaused);
        assert_eq!(says(&mut app), None);
    }

    #[test]
    fn a_shot_at_somebody_else_and_an_interface_that_stops_time_stay_quiet() {
        let mut app = alarm_app();
        let player = app
            .world_mut()
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let enemy = app.world_mut().spawn(SpaceshipRootMarker).id();
        open(&mut app, PauseStates::Interface);

        shoot(&mut app, player, enemy);
        assert_eq!(says(&mut app), None, "the player's own fire");

        app.insert_resource(InterfaceTimeType::Stops);
        shoot(&mut app, enemy, player);
        assert_eq!(says(&mut app), None, "nothing can happen to a held world");
    }
}
