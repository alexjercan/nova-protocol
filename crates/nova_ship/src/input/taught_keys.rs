//! Which keycaps stand for an action in what the player reads: the keybind
//! dock's chips and the key tokens in message text draw the same ones.

use bevy::prelude::*;
use nova_gameplay::prelude::SectionClass;
use nova_input::prelude::*;

use super::bindings::section_default_bindings;

/// The keys a section holds rather than the rig, by the name a message gives
/// them. The player binds each on the section itself, so no row of the
/// bindings table has one.
const SECTION_KEYS: [(&str, SectionClass); 4] = [
    ("fire", SectionClass::Turret),
    ("torpedo", SectionClass::Torpedo),
    ("railgun", SectionClass::Railgun),
    ("mine", SectionClass::Mining),
];

/// The verbs a pad answers with a chord: the RCS modifier, held, and the
/// button of the verb named second.
const PAD_CHORDS: [(&str, &str); 2] =
    [("dock", "autopilot_goto"), ("dock_helm", "autopilot_orbit")];

/// The action held first in every one of [`PAD_CHORDS`].
const CHORD_MODIFIER: &str = "rcs_modifier";

/// Whether a message may name `action` in a key token: a row of `bindings`,
/// or one of the section keys.
pub fn is_taught_key(bindings: &InputBindings, action: &str) -> bool {
    bindings.get(action).is_some() || SECTION_KEYS.iter().any(|(name, _)| *name == action)
}

/// The keycap a set of sources draws: the first one on the device the player
/// pressed last, else the first one at all.
pub(crate) fn section_key(sources: &[InputSource], device: InputDeviceType) -> Option<String> {
    let on_device = |source: &&InputSource| {
        matches!(source, InputSource::Gamepad(_)) == (device == InputDeviceType::Pad)
    };
    sources
        .iter()
        .find(on_device)
        .or(sources.first())
        .map(|source| source.glyph_label())
}

/// The keycap labels that stand for `action` on `device`, in press order: two
/// for a pad chord, one for the rest, none for an unknown action or one with
/// nothing bound. An action that is an axis and no button gives the axis
/// (`Mouse`, `Right Stick`).
///
/// On the desk a key that holds Space beside another draws Space: it is the
/// one the game teaches, whatever the order of the row.
pub fn taught_keys(bindings: &InputBindings, action: &str, device: InputDeviceType) -> Vec<String> {
    if let Some((_, class)) = SECTION_KEYS.iter().find(|(name, _)| *name == action) {
        return section_default_bindings(*class, &[])
            .and_then(|sources| section_key(&sources, device))
            .into_iter()
            .collect();
    }
    let Some(row) = bindings.get(action) else {
        return Vec::new();
    };
    if device == InputDeviceType::Pad && row.gamepad.is_empty() {
        let pad = |name: &str| {
            bindings
                .get(name)
                .and_then(|row| row.gamepad.first())
                .map(|source| source.glyph_label())
        };
        let rides = PAD_CHORDS.iter().find(|(verb, _)| *verb == action);
        if let Some((modifier, button)) =
            rides.and_then(|(_, rides)| pad(CHORD_MODIFIER).zip(pad(rides)))
        {
            return vec![modifier, button];
        }
    }
    let space = InputSource::Keyboard(KeyCode::Space);
    if let Some(source) = row.hint_source(device) {
        let taught = if device == InputDeviceType::Desk
            && matches!(source, InputSource::Keyboard(_))
            && row.keyboard.contains(&space)
        {
            space
        } else {
            source
        };
        return vec![taught.glyph_label()];
    }
    let (own, other) = match device {
        InputDeviceType::Desk => (row.keyboard_chips(), row.gamepad_chips()),
        InputDeviceType::Pad => (row.gamepad_chips(), row.keyboard_chips()),
    };
    own.into_iter()
        .chain(other)
        .next()
        .map(|chip| chip.glyph.unwrap_or(chip.text))
        .into_iter()
        .collect()
}
