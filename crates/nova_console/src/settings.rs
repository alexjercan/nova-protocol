//! The Setting commands: the same persisted player settings the settings
//! screen writes.
//!
//! Every one follows one grammar: the bare command READS the setting, the
//! command with a value CHANGES it. Nothing here marks the run, and nothing
//! here writes the store directly - `nova_menu` persists on change, so a value
//! written into the live resource is saved and shown by the settings UI on its
//! own.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_gameplay::prelude::*;
use nova_input::prelude::*;
use nova_menu::prelude::WindowModeSetting;
use nova_sound::prelude::*;

const CLASS: CommandClass = CommandClass::Setting;

/// `graphics [low|medium|high]`. Reads `custom` when the budget matches no
/// preset; a preset is the only thing the word sets.
pub fn graphics(world: &mut World, value: Option<&str>) -> CommandResult {
    let Some(current) = world.get_resource::<GraphicsBudget>().copied() else {
        return CommandResult::error("graphics", Some(CLASS), "no graphics setting is loaded");
    };
    let Some(word) = value else {
        return read("graphics", format!("quality is {}", quality_label(current)));
    };
    let Some(wanted) = GraphicsQuality::ALL
        .into_iter()
        .find(|quality| quality.label().eq_ignore_ascii_case(word))
    else {
        return CommandResult::error(
            "graphics",
            Some(CLASS),
            format!(
                "graphics: no preset named '{word}' ({})",
                GraphicsQuality::ALL
                    .iter()
                    .map(|quality| quality.label().to_lowercase())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    };
    *world.resource_mut::<GraphicsBudget>() = GraphicsBudget::for_quality(wanted);
    changed("graphics", format!("quality is {}", wanted.label()))
}

/// The preset a budget reads as, `Custom` when it is none of them.
fn quality_label(budget: GraphicsBudget) -> &'static str {
    budget.preset().map_or("Custom", GraphicsQuality::label)
}

/// `window [windowed|borderless]`.
pub fn window(world: &mut World, value: Option<&str>) -> CommandResult {
    let Some(current) = world.get_resource::<WindowModeSetting>().copied() else {
        return CommandResult::error("window", Some(CLASS), "no window setting is loaded");
    };
    let Some(word) = value else {
        return read("window", format!("mode is {}", window_label(current)));
    };
    let wanted = match word.to_ascii_lowercase().as_str() {
        "windowed" => WindowModeSetting::Windowed,
        "borderless" => WindowModeSetting::Borderless,
        _ => {
            return CommandResult::error(
                "window",
                Some(CLASS),
                format!("window: no mode named '{word}' (windowed, borderless)"),
            )
        }
    };
    *world.resource_mut::<WindowModeSetting>() = wanted;
    changed("window", format!("mode is {}", window_label(wanted)))
}

/// The mixer channels `volume` addresses, in the order the command prints them.
const CHANNELS: [&str; 4] = ["master", "effects", "interface", "music"];

/// `volume` / `volume <channel>` / `volume <channel> <0..1>`.
pub fn volume(world: &mut World, args: &[String]) -> CommandResult {
    let Some(channel) = args.first() else {
        let rows = CHANNELS
            .iter()
            .map(|channel| {
                TerminalRow::output(format!(
                    "  {channel:<9}  {:.2}",
                    read_channel(world, channel).unwrap_or_default()
                ))
            })
            .collect();
        return CommandResult::ok("volume", CLASS, "listed 4 channels").with_rows(rows);
    };
    let channel = channel.to_ascii_lowercase();
    let Some(current) = read_channel(world, &channel) else {
        return CommandResult::error(
            "volume",
            Some(CLASS),
            format!(
                "volume: no channel named '{channel}' ({})",
                CHANNELS.join(", ")
            ),
        );
    };
    let Some(word) = args.get(1) else {
        return read("volume", format!("{channel} is {current:.2}"));
    };
    let Ok(wanted) = word.parse::<f32>() else {
        return CommandResult::error(
            "volume",
            Some(CLASS),
            format!("volume: '{word}' is not a number between 0 and 1"),
        );
    };
    if !(0.0..=1.0).contains(&wanted) {
        return CommandResult::error(
            "volume",
            Some(CLASS),
            format!("volume: {wanted} is outside 0..1"),
        );
    }
    write_channel(world, &channel, wanted);
    changed("volume", format!("{channel} is {wanted:.2}"))
}

/// `bind <action> <input>`. `wire` is the qualified action name.
pub fn bind(world: &mut World, wire: &str, source: &str) -> CommandResult {
    let Some(wanted) = InputSource::parse(source) else {
        return CommandResult::error(
            "bind",
            Some(CLASS),
            format!("bind: '{source}' is not an input source"),
        );
    };
    let Some(mut table) = world.get_resource_mut::<InputBindings>() else {
        return CommandResult::error("bind", Some(CLASS), "no input registry is loaded");
    };
    let Some(found) = table.by_wire_name(wire) else {
        return CommandResult::error(
            "bind",
            Some(CLASS),
            format!("bind: no action named '{wire}'"),
        );
    };
    let (action, current) = (found.name, found.spec());
    // A source belongs to the column of its own device, and the other column
    // is kept: the shared rule every rebind surface keeps, so a pad
    // source moves the pad half and leaves the key alone.
    let spec = current.captured(wanted);
    // A source another live action already answers on is refused HERE. Nothing
    // in this crate writes the store - `nova_menu` persists on change - so an
    // accepted collision is saved, put back by the next load behind a `warn!`,
    // and the player is never told their binding went away.
    let held_by = table
        .conflict_for(action, wanted)
        .map(|taken_by| taken_by.label.to_string());
    if let RebindVerdict::Refuse(line) = rebind_verdict(RebindSurface::Console, wanted, held_by) {
        return CommandResult::refused("bind", CLASS, format!("bind: {line}"));
    }
    if let Err(reason) = table.commit_rebind(action, spec) {
        return CommandResult::refused(
            "bind",
            CLASS,
            format!("bind: {reason}; see `bindings {wire}`"),
        );
    }
    let display = binding_line(world, wire);
    changed("bind", format!("{wire} is {display}"))
}

/// `bind reset <action>`. `wire` is the qualified action name.
pub fn bind_reset(world: &mut World, wire: &str) -> CommandResult {
    let Some(mut table) = world.get_resource_mut::<InputBindings>() else {
        return CommandResult::error("bind reset", Some(CLASS), "no input registry is loaded");
    };
    let Some(action) = table.by_wire_name(wire).map(|action| action.name) else {
        return CommandResult::error(
            "bind reset",
            Some(CLASS),
            format!("bind reset: no action named '{wire}'"),
        );
    };
    if !table.reset(action) {
        return CommandResult::refused(
            "bind reset",
            CLASS,
            format!("bind reset: '{wire}' would not take its own default"),
        );
    }
    let display = binding_line(world, wire);
    changed("bind reset", format!("{wire} is {display}"))
}

/// `settings`: every setting a command can read, in one block.
pub fn settings(world: &mut World) -> CommandResult {
    let quality = world
        .get_resource::<GraphicsBudget>()
        .copied()
        .unwrap_or_default();
    let mode = world
        .get_resource::<WindowModeSetting>()
        .copied()
        .unwrap_or_default();
    let moved = world
        .get_resource::<InputBindings>()
        .map_or(0, |table| table.overrides().len());
    let mut rows = vec![
        TerminalRow::info(format!("GRAPHICS ..... {}", quality_label(quality))),
        TerminalRow::output(format!("WINDOW ....... {}", window_label(mode))),
    ];
    rows.extend(CHANNELS.iter().map(|channel| {
        TerminalRow::output(format!(
            "{:<12} {:.2}",
            format!("{}.", channel.to_uppercase()),
            read_channel(world, channel).unwrap_or_default()
        ))
    }));
    rows.push(TerminalRow::output(format!("KEYBINDS ..... {moved} moved")));
    CommandResult::ok("settings", CommandClass::ReadOnly, "listed the settings").with_rows(rows)
}

/// Reading a setting: the answer is the value, printed once.
fn read(name: &'static str, detail: String) -> CommandResult {
    CommandResult::ok(name, CLASS, detail.clone()).with_rows(vec![TerminalRow::output(detail)])
}

/// Changing one: the same line, marked so the shell shows it landed.
fn changed(name: &'static str, detail: String) -> CommandResult {
    CommandResult::ok(name, CLASS, detail.clone()).with_rows(vec![TerminalRow::info(detail)])
}

fn window_label(mode: WindowModeSetting) -> &'static str {
    match mode {
        WindowModeSetting::Windowed => "windowed",
        WindowModeSetting::Borderless => "borderless",
    }
}

/// One mixer channel's current factor, or `None` when the name is not a
/// channel.
fn read_channel(world: &World, channel: &str) -> Option<f32> {
    match channel {
        "master" => world.get_resource::<MasterVolume>().map(|v| v.factor()),
        "effects" => world.get_resource::<WorldVolume>().map(|v| v.factor()),
        "interface" => world.get_resource::<InterfaceVolume>().map(|v| v.factor()),
        "music" => world.get_resource::<MusicVolume>().map(|v| v.factor()),
        _ => None,
    }
}

fn write_channel(world: &mut World, channel: &str, value: f32) {
    match channel {
        "master" => world.resource_mut::<MasterVolume>().0 = value,
        "effects" => world.resource_mut::<WorldVolume>().0 = value,
        "interface" => world.resource_mut::<InterfaceVolume>().0 = value,
        "music" => world.resource_mut::<MusicVolume>().0 = value,
        _ => {}
    }
}

/// What one action reads as now, both columns.
fn binding_line(world: &World, wire: &str) -> String {
    world
        .get_resource::<InputBindings>()
        .and_then(|table| table.by_wire_name(wire))
        .map(|action| {
            format!(
                "{} / {}",
                action.keyboard_display(),
                action.gamepad_display()
            )
        })
        .unwrap_or_else(|| "Unbound".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mixer with all four channels at half, which is what `volume` reads
    /// and writes.
    fn mixer() -> World {
        let mut world = World::new();
        world.insert_resource(MasterVolume(0.5));
        world.insert_resource(WorldVolume(0.5));
        world.insert_resource(InterfaceVolume(0.5));
        world.insert_resource(MusicVolume(0.5));
        world
    }

    /// One action bound on both devices, so a rebind of either column has the
    /// other one to keep.
    fn bound() -> World {
        let mut world = World::new();
        world.insert_resource(InputBindings::from_actions([ActionBinding::new(
            "fire", "WEAPONS", "Fire",
        )
        .keyboard([InputSource::parse("Space").expect("Space is bindable")])
        .gamepad([
            InputSource::parse("pad:south").expect("the south pad button is bindable")
        ])]));
        world
    }

    /// A factor is a fraction of full, so anything outside it is refused and
    /// the mixer keeps what it had.
    #[test]
    fn a_volume_outside_the_range_is_not_written() {
        let mut world = mixer();
        for word in ["1.5", "-0.1", "loud"] {
            let result = volume(&mut world, &["effects".to_string(), word.to_string()]);
            assert_eq!(result.status, CommandStatus::Error, "{word}");
            assert!(
                (world.resource::<WorldVolume>().factor() - 0.5).abs() < f32::EPSILON,
                "'{word}' moved the channel"
            );
        }
        let result = volume(&mut world, &["effects".to_string(), "0.25".to_string()]);
        assert_eq!(result.status, CommandStatus::Ok);
        assert!((world.resource::<WorldVolume>().factor() - 0.25).abs() < f32::EPSILON);
    }

    /// A source belongs to the column of its own device, and rebinding one
    /// column leaves the other one alone.
    #[test]
    fn a_bind_lands_in_the_column_of_its_own_device() {
        let mut world = bound();
        let result = bind(&mut world, "weapons.fire", "K");
        assert_eq!(result.status, CommandStatus::Ok, "{}", result.detail);
        assert!(
            result.detail.starts_with("weapons.fire is K"),
            "{}",
            result.detail
        );
        let table = world.resource::<InputBindings>();
        let action = table.get("fire").expect("the action stays registered");
        assert_eq!(action.keyboard, vec![InputSource::parse("K").unwrap()]);
        assert_eq!(
            action.gamepad,
            vec![InputSource::parse("pad:south").unwrap()],
            "a keyboard bind kept the pad column"
        );

        // A bare name, and the name under another group, are no action.
        for wrong in ["fire", "flight.fire"] {
            let result = bind(&mut world, wrong, "J");
            assert_eq!(result.status, CommandStatus::Error, "{wrong}");
            let result = bind_reset(&mut world, wrong);
            assert_eq!(result.status, CommandStatus::Error, "{wrong}");
        }

        let result = bind(&mut world, "weapons.fire", "pad:east");
        assert_eq!(result.status, CommandStatus::Ok, "{}", result.detail);
        let action = world
            .resource::<InputBindings>()
            .get("fire")
            .expect("the action stays registered");
        assert_eq!(
            action.gamepad,
            vec![InputSource::parse("pad:east").unwrap()]
        );
        assert_eq!(
            action.keyboard,
            vec![InputSource::parse("K").unwrap()],
            "a pad bind kept the keyboard column"
        );
    }

    /// A source another live action already answers on is refused AT THE BIND.
    ///
    /// Accepting it was worse than refusing: the value reaches the store, the
    /// next launch hands it to `apply_overrides`, and `drop_stored_conflicts`
    /// puts it back behind a `warn!` - so the player set a binding, used it,
    /// and found it gone after a restart with nothing on screen saying why.
    #[test]
    fn a_bind_onto_a_source_another_action_holds_is_refused_by_name() {
        let mut world = World::new();
        world.insert_resource(InputBindings::from_actions([
            ActionBinding::new("fire", "WEAPONS", "Fire")
                .keyboard([InputSource::parse("Space").expect("Space is bindable")]),
            ActionBinding::new("main_drive", "FLIGHT", "Main Drive")
                .keyboard([InputSource::parse("W").expect("W is bindable")]),
        ]));

        let result = bind(&mut world, "weapons.fire", "W");

        assert_eq!(result.status, CommandStatus::Refused, "{}", result.detail);
        assert!(
            result.detail.contains("Main Drive"),
            "the refusal names what holds the source; it read {:?}",
            result.detail
        );
        let table = world.resource::<InputBindings>();
        assert_eq!(
            table.get("fire").expect("registered").keyboard,
            vec![InputSource::parse("Space").unwrap()],
            "the refused bind left the action alone"
        );
        assert!(
            table.overrides().is_empty(),
            "and wrote nothing for the next load to take back"
        );
    }
}
