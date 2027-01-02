//! Up, Down and Enter on the main menu's list of entries.
//!
//! The keys stand on one row, marked [`TileRowKeyed`]. The mark is no
//! `InputFocus`, for the reason `step_start_role_with_keys` gives. The notice
//! cards in the corner take no part: each of their actions is an entry of the
//! list or a switch in Settings.

use bevy::{
    picking::{hover::Hovered, pointer::PointerLocation},
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::Activate,
};
use nova_gameplay::prelude::{play_menu_focus, PauseStates};
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{
    prelude::{in_input_mode, InputMode},
    screen::scroll_row_into_view,
    widget::{TileRowKeyed, TileRowType},
};

#[cfg(not(target_arch = "wasm32"))]
use crate::world_stopped::WorldStoppedOverlay;
use crate::{menu_fit::MenuFitType, menu_ui::MenuListFrame};

/// Whether the arrows and Enter are the menu's to read: no field, rebind or
/// report has the keyboard, and the command shell is not open over the menu.
/// The shell reads the same keys and claims no input mode.
pub(crate) fn menu_has_the_keys() -> impl bevy::ecs::schedule::SystemCondition<()> {
    in_input_mode(InputMode::Normal).and_then(not(in_state(PauseStates::Commands)))
}

/// The entries of the list that can be pressed.
type MenuRows<'w, 's> = Query<
    'w,
    's,
    (&'static Hovered, Has<TileRowKeyed>),
    (With<TileRowType>, Without<InteractionDisabled>),
>;

/// Move the mark to the entry above on Up and below on Down, stopping at the
/// ends of the list, and press the marked entry on Enter.
///
/// The first step goes on from the entry under the pointer, else it marks the
/// first entry. Until then Enter does nothing.
///
/// A pointer that moves takes the mark away. `pointed` is where it was: the
/// window also reports a pointer that stands still, as when the command shell
/// closes.
///
/// A mark that stands when an entry opens a window is still there when the
/// window closes, also when its entry was drawn again in between: Load draws
/// Continue, New Game and Load again. `kept` is that mark: the list and the
/// entry's name.
///
/// The list must already be in view on the frame before: an Enter that closes
/// the window over it must not press an entry too.
pub(crate) fn step_menu_with_keys(
    keys: Res<ButtonInput<KeyCode>>,
    frames: Query<&Visibility, With<MenuListFrame>>,
    #[cfg(not(target_arch = "wasm32"))] reports: Query<(), With<WorldStoppedOverlay>>,
    lists: Query<(Entity, &MenuFitType)>,
    children: Query<&Children>,
    names: Query<&Name>,
    rows: MenuRows,
    keyed: Query<Entity, With<TileRowKeyed>>,
    pointers: Query<&PointerLocation>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut was_shown: Local<bool>,
    mut pointed: Local<Vec<Vec2>>,
    mut kept: Local<Option<(Entity, Name)>>,
    mut commands: Commands,
) {
    let shown = frames.iter().any(|frame| *frame != Visibility::Hidden);
    #[cfg(not(target_arch = "wasm32"))]
    let shown = shown && reports.is_empty();
    let was_shown = std::mem::replace(&mut *was_shown, shown);
    let pointing: Vec<Vec2> = pointers
        .iter()
        .filter_map(|pointer| pointer.location.as_ref().map(|at| at.position))
        .collect();
    let moved = *pointed != pointing;
    *pointed = pointing;
    if !shown {
        return;
    }
    let Some((list, _)) = lists.iter().find(|(_, part)| **part == MenuFitType::Groups) else {
        return;
    };
    // The entries in the order that the list draws: group by group.
    let order = || {
        children
            .iter_descendants_depth_first(list)
            .filter(|entity| rows.contains(*entity))
    };
    if keyed.is_empty() {
        // A name from a menu that is gone finds nothing here.
        if let Some((_, name)) = kept.take().filter(|(of, _)| *of == list) {
            if let Some(row) = order().find(|row| names.get(*row).is_ok_and(|found| *found == name))
            {
                commands.entity(row).try_insert(TileRowKeyed);
                *kept = Some((list, name));
                return;
            }
        }
    }
    if !was_shown {
        return;
    }

    let up = keys.just_pressed(KeyCode::ArrowUp);
    if up || keys.just_pressed(KeyCode::ArrowDown) {
        let order: Vec<Entity> = order().collect();
        let find = |wanted: fn((&Hovered, bool)) -> bool| {
            order
                .iter()
                .position(|row| rows.get(*row).is_ok_and(wanted))
        };
        let marked = find(|(_, keyed)| keyed);
        let to = match marked.or_else(|| find(|(hovered, _)| hovered.get())) {
            Some(at) if up => at.saturating_sub(1),
            Some(at) => (at + 1).min(order.len() - 1),
            None => 0,
        };
        let Some(&row) = order.get(to) else {
            return;
        };
        if marked == Some(to) {
            return;
        }
        for previous in &keyed {
            commands.entity(previous).try_remove::<TileRowKeyed>();
        }
        commands.entity(row).try_insert(TileRowKeyed);
        *kept = names.get(row).ok().map(|name| (list, name.clone()));
        play_menu_focus(&mut commands, bank.as_deref());
        return;
    }

    if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        if let Some(entity) = keyed.iter().find(|row| rows.contains(*row)) {
            commands.trigger(Activate { entity });
        }
        return;
    }

    if moved {
        *kept = None;
        for row in &keyed {
            commands.entity(row).try_remove::<TileRowKeyed>();
        }
    }
}

/// Scroll the list until the newly marked entry is in view. After layout, so
/// the entry has a place.
pub(crate) fn show_keyed_row(
    mut lists: Query<(
        &MenuFitType,
        &mut ScrollPosition,
        &ComputedNode,
        &UiGlobalTransform,
    )>,
    rows: Query<(&ComputedNode, &UiGlobalTransform), Added<TileRowKeyed>>,
) {
    let Ok((row, row_at)) = rows.single() else {
        return;
    };
    for (part, mut scroll, list, list_at) in &mut lists {
        if *part == MenuFitType::Groups {
            scroll_row_into_view(&mut scroll, (list, list_at), (row, row_at));
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        camera::NormalizedRenderTarget, picking::pointer::Location, state::app::StatesPlugin,
        ui_widgets::observe, window::WindowRef,
    };

    use super::*;

    /// The names of the pressed entries, in order.
    #[derive(Resource, Default)]
    struct Opened(Vec<String>);

    /// The list with a group of two entries over a group of one, in view for a
    /// frame, and a pointer that stands still.
    fn menu() -> App {
        let mut app = App::new();
        app.add_plugins(StatesPlugin)
            .init_state::<PauseStates>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Opened>()
            .add_systems(Update, step_menu_with_keys.run_if(menu_has_the_keys()));
        let pointer = pointer_at(&mut app, 60.0);
        app.world_mut().spawn(pointer);
        app.world_mut()
            .spawn((MenuListFrame, Visibility::Visible))
            .with_children(|frame| {
                frame.spawn(MenuFitType::Groups).with_children(|list| {
                    for names in [&["New Game", "Load"][..], &["Exit"][..]] {
                        list.spawn(MenuFitType::Group).with_children(|group| {
                            for name in names {
                                group.spawn((
                                    Name::new(*name),
                                    TileRowType::Plain,
                                    Hovered::default(),
                                    observe(open),
                                ));
                            }
                        });
                    }
                });
            });
        app.update();
        app
    }

    fn pointer_at(app: &mut App, x: f32) -> PointerLocation {
        let window = app.world_mut().spawn_empty().id();
        PointerLocation::new(Location {
            target: NormalizedRenderTarget::Window(
                WindowRef::Entity(window).normalize(None).unwrap(),
            ),
            position: Vec2::new(x, 60.0),
        })
    }

    /// The window reports the pointer at `x`.
    fn point(app: &mut App, x: f32) {
        let at = pointer_at(app, x);
        let mut pointers = app.world_mut().query::<&mut PointerLocation>();
        *pointers.single_mut(app.world_mut()).unwrap() = at;
    }

    fn open(activate: On<Activate>, names: Query<&Name>, mut opened: ResMut<Opened>) {
        opened
            .0
            .push(names.get(activate.entity).unwrap().to_string());
    }

    /// One frame with `key` going down in it, and the entry marked after it.
    fn press(app: &mut App, key: KeyCode) -> Option<String> {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
        marked(app)
    }

    fn marked(app: &mut App) -> Option<String> {
        let mut rows = app
            .world_mut()
            .query_filtered::<&Name, With<TileRowKeyed>>();
        let rows: Vec<_> = rows.iter(app.world()).map(Name::to_string).collect();
        assert!(rows.len() <= 1, "more than one marked entry: {rows:?}");
        rows.into_iter().next()
    }

    fn show_list(app: &mut App, shown: Visibility) {
        let mut frames = app
            .world_mut()
            .query_filtered::<&mut Visibility, With<MenuListFrame>>();
        *frames.single_mut(app.world_mut()).unwrap() = shown;
    }

    #[test]
    fn the_arrows_step_through_the_groups_and_stop_at_the_ends() {
        let mut app = menu();
        for (key, entry) in [
            (KeyCode::ArrowDown, "New Game"),
            (KeyCode::ArrowDown, "Load"),
            (KeyCode::ArrowDown, "Exit"),
            (KeyCode::ArrowDown, "Exit"),
            (KeyCode::ArrowUp, "Load"),
            (KeyCode::ArrowUp, "New Game"),
            (KeyCode::ArrowUp, "New Game"),
        ] {
            assert_eq!(press(&mut app, key).as_deref(), Some(entry));
        }
    }

    #[test]
    fn enter_presses_the_marked_entry_and_nothing_without_one() {
        let mut app = menu();
        press(&mut app, KeyCode::Enter);
        assert!(app.world().resource::<Opened>().0.is_empty());

        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.world().resource::<Opened>().0, ["Load"]);
    }

    #[test]
    fn the_first_step_goes_on_from_the_entry_under_the_pointer() {
        let mut app = menu();
        let mut rows = app.world_mut().query::<(Entity, &Name)>();
        let (load, _) = rows
            .iter(app.world())
            .find(|(_, name)| name.as_str() == "Load")
            .unwrap();
        app.world_mut().entity_mut(load).insert(Hovered(true));
        assert_eq!(press(&mut app, KeyCode::ArrowDown).as_deref(), Some("Exit"));
    }

    #[test]
    fn a_pointer_that_moves_takes_the_mark_away() {
        let mut app = menu();
        press(&mut app, KeyCode::ArrowDown);
        app.update();
        assert_eq!(marked(&mut app).as_deref(), Some("New Game"));

        point(&mut app, 60.0);
        app.update();
        assert_eq!(marked(&mut app).as_deref(), Some("New Game"));

        point(&mut app, 61.0);
        app.update();
        assert_eq!(marked(&mut app), None);
    }

    #[test]
    fn the_enter_that_closes_a_window_presses_no_entry() {
        let mut app = menu();
        press(&mut app, KeyCode::ArrowDown);
        show_list(&mut app, Visibility::Hidden);
        app.update();
        press(&mut app, KeyCode::Enter);

        show_list(&mut app, Visibility::Visible);
        press(&mut app, KeyCode::Enter);
        assert!(app.world().resource::<Opened>().0.is_empty());

        // The mark is still there for the next Enter.
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.world().resource::<Opened>().0, ["New Game"]);
    }

    #[test]
    fn the_command_shell_over_the_menu_keeps_its_arrows_and_enter() {
        let mut app = menu();
        press(&mut app, KeyCode::ArrowDown);
        app.insert_resource(NextState::Pending(PauseStates::Commands));
        press(&mut app, KeyCode::ArrowDown);
        assert_eq!(press(&mut app, KeyCode::Enter).as_deref(), Some("New Game"));
        assert!(app.world().resource::<Opened>().0.is_empty());

        app.insert_resource(NextState::Pending(PauseStates::Unpaused));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.world().resource::<Opened>().0, ["New Game"]);
    }

    #[test]
    fn a_mark_stays_on_an_entry_that_is_drawn_again_behind_a_window() {
        let mut app = menu();
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::ArrowDown);
        show_list(&mut app, Visibility::Hidden);
        let mut rows = app
            .world_mut()
            .query_filtered::<(Entity, &ChildOf), With<TileRowKeyed>>();
        let (row, group) = rows.single(app.world()).unwrap();
        let group = group.parent();
        app.world_mut().despawn(row);
        app.world_mut().spawn((
            Name::new("Load"),
            TileRowType::Plain,
            Hovered::default(),
            ChildOf(group),
        ));
        app.update();
        assert_eq!(marked(&mut app), None);

        show_list(&mut app, Visibility::Visible);
        app.update();
        assert_eq!(marked(&mut app).as_deref(), Some("Load"));
    }
}
