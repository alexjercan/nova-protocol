//! The gallery keyboard: selection, paging, focus, the pick key and the
//! filter field; and the wheel, which pages the grid. Opening is the host's:
//! a key or a button sets [`GalleryState::open`].
//!
//! Letters reach the FILTER only while the filter field itself is focused.
//! Swallowing every keystroke made the field the only thing the keyboard could
//! do, which is the wrong trade for a browser you are meant to pass through:
//! unfocused, the letters are free for the shortcuts below. Change this module
//! when the browse keys change.

use bevy::{
    input::{
        keyboard::KeyboardInput,
        mouse::{MouseScrollUnit, MouseWheel},
    },
    picking::hover::Hovered,
    prelude::*,
};
use nova_gameplay::prelude::{play_menu_back, play_menu_select};
use nova_sound::prelude::{SoundBank, UiSfx};

use super::{
    catalog,
    ui::{GalleryCell, GalleryGrid},
    GalleryHost, GalleryLayout, GalleryListing, GalleryState, HeldPart,
};
use crate::prelude::*;

/// Takes whatever part is under the pointer - the same pipette the build view
/// uses on a placed section.
pub const GALLERY_PICK_KEY: KeyCode = KeyCode::KeyQ;

/// Puts the caret in the filter field, the way `/` does in every list that has
/// ever had a search box.
pub const GALLERY_FILTER_KEY: KeyCode = KeyCode::Slash;

/// Drive the open gallery from the keyboard.
pub fn gallery_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mut typed: MessageReader<KeyboardInput>,
    sections: Res<GameSections>,
    layout: Res<GalleryLayout>,
    host: Query<Option<&GalleryListing>, With<GalleryHost>>,
    hovered: Query<(&GalleryCell, &Hovered)>,
    mut state: ResMut<GalleryState>,
    mut held: ResMut<HeldPart>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if !state.open {
        // Drain, so a keypress made before the gallery opened is not replayed
        // into the filter on the frame it opens.
        typed.clear();
        return;
    }

    let listing = host.single().ok().flatten();
    let listed = catalog::browsable(
        &sections,
        listing,
        state.category,
        &state.filter,
        state.available_only,
    );
    let mut next = state.clone();

    // Escape backs out one step at a time: out of the filter field, then out of
    // the focus card, then out of the gallery.
    if keys.just_pressed(KeyCode::Escape) {
        if next.filter_focused {
            next.filter_focused = false;
        } else if next.focused {
            next.focused = false;
        } else {
            next.open = false;
        }
    } else if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter) {
        if next.filter_focused {
            // Enter in a search box means "the top hit", so it leaves the field
            // AND opens what the filter narrowed to. Leaving the field alone
            // would cost a second Enter to see the one part you just typed the
            // name of.
            next.filter_focused = false;
            next.focused = !listed.is_empty();
        } else if next.focused {
            // A part the host cannot craft stays on its card, hand empty.
            if let Some(id) = next.placeable_id(&sections, listing) {
                held.0 = Some(id);
                next.open = false;
                next.focused = false;
            }
        } else if !listed.is_empty() {
            next.focused = true;
        }
    }

    // The pipette: point at a tile, take that part, go back to building. The
    // pointer already says which part you mean, so this is the whole gesture -
    // no focus card, no Place button, no second click.
    if !next.filter_focused && keys.just_pressed(GALLERY_PICK_KEY) {
        if let Some(cell) = hovered
            .iter()
            .find(|(_, hovered)| hovered.get())
            .map(|(cell, _)| cell.listed)
        {
            next.selected = cell;
            if let Some(id) = next.placeable_id(&sections, listing) {
                held.0 = Some(id);
                next.open = false;
                next.focused = false;
            }
        }
    }

    if !next.filter_focused && keys.just_pressed(GALLERY_FILTER_KEY) {
        next.filter_focused = true;
    }

    // Navigation stays live while the filter is focused: arrows carry no text,
    // so nothing is ambiguous, and narrowing then arrowing is one gesture.
    if !next.focused {
        for (key, delta) in [
            (KeyCode::ArrowLeft, -1),
            (KeyCode::ArrowRight, 1),
            (KeyCode::ArrowUp, -(layout.cols() as isize)),
            (KeyCode::ArrowDown, layout.cols() as isize),
            (KeyCode::PageUp, -(layout.page() as isize)),
            (KeyCode::PageDown, layout.page() as isize),
        ] {
            if keys.just_pressed(key) {
                next.step(delta, listed.len());
            }
        }
    } else {
        // The focus card cycles through the same filtered list.
        for (key, delta) in [(KeyCode::ArrowLeft, -1), (KeyCode::ArrowRight, 1)] {
            if keys.just_pressed(key) {
                next.step(delta, listed.len());
            }
        }
    }

    // Drained every frame, focused or not: an unread queue would replay the
    // keys pressed while browsing into the field the moment it took focus.
    let pressed: Vec<_> = typed
        .read()
        .filter(|event| event.state.is_pressed())
        .map(|event| (event.key_code, event.text.clone()))
        .collect();
    // Gated on the focus the field had BEFORE this frame, so the `/` that
    // focuses it is not also the first character typed into it.
    if state.filter_focused {
        let pressed = pressed.iter().map(|(key, text)| (*key, text.as_deref()));
        if edit_filter(&mut next, pressed) {
            // A narrower list can leave the selection past its end.
            let listed = catalog::browsable(
                &sections,
                listing,
                next.category,
                &next.filter,
                next.available_only,
            );
            next.step(0, listed.len());
        }
    }

    // The keys speak with the voices of the buttons they stand in for.
    if keys.just_pressed(KeyCode::Escape) {
        play_menu_back(&mut commands, bank.as_deref());
    } else if (next.focused && !state.focused) || !next.open {
        play_menu_select(&mut commands, bank.as_deref());
    }

    if *state != next {
        *state = next;
    }
}

/// The pixel scroll that pages the grid once, the travel of a few wheel
/// notches. A trackpad reports pixels many times a second, and a page per
/// report would run off the end of the catalog in one swipe.
const WHEEL_PAGE_PX: f32 = 100.0;

/// Page the grid by the wheel while the pointer is over it: a notch down is
/// the next page, a notch up the previous one, as the `>` and `<` buttons.
/// The focus card keeps the wheel for its zoom (`super::scene`), and a wheel
/// turned anywhere else pages nothing and leaves no travel behind.
pub(crate) fn page_gallery_by_wheel(
    mut wheel: MessageReader<MouseWheel>,
    sections: Res<GameSections>,
    layout: Res<GalleryLayout>,
    host: Query<Option<&GalleryListing>, With<GalleryHost>>,
    grid: Query<&Hovered, With<GalleryGrid>>,
    mut state: ResMut<GalleryState>,
    mut travel: Local<f32>,
) {
    let notches: f32 = wheel
        .read()
        .map(|event| match event.unit {
            MouseScrollUnit::Line => event.y,
            MouseScrollUnit::Pixel => event.y / WHEEL_PAGE_PX,
        })
        .sum();
    if !state.open || state.focused || !grid.iter().any(Hovered::get) {
        *travel = 0.0;
        return;
    }
    *travel += notches;
    let pages = travel.trunc();
    if pages == 0.0 {
        return;
    }
    *travel -= pages;
    let listing = host.single().ok().flatten();
    let listed = catalog::browsable(
        &sections,
        listing,
        state.category,
        &state.filter,
        state.available_only,
    );
    // winit's sign: a positive notch scrolls toward the top, the page before.
    let mut next = state.clone();
    next.step(-(pages as isize) * layout.page() as isize, listed.len());
    if next.selected != state.selected {
        state.selected = next.selected;
    }
}

/// Apply typed characters to the filter, returning whether it changed.
///
/// Takes `(key, produced text)` pairs rather than the events themselves: the
/// text is what a keypress MEANS under the player's layout, and the pure form
/// is what the tests drive. Control keys (arrows, Enter, Esc) produce no text
/// and the navigation above already owns them.
fn edit_filter<'a>(
    state: &mut GalleryState,
    keys: impl Iterator<Item = (KeyCode, Option<&'a str>)>,
) -> bool {
    let mut changed = false;
    for (key, text) in keys {
        if key == KeyCode::Backspace {
            changed |= state.filter.pop().is_some();
            continue;
        }
        let Some(text) = text else {
            continue;
        };
        for character in text.chars().filter(|character| !character.is_control()) {
            state.filter.push(character);
            changed = true;
        }
    }
    if changed {
        // A new filter renumbers the list; keep the selection on the first
        // match rather than on whatever now sits at the old index.
        state.selected = 0;
        state.focused = false;
    }
    changed
}
