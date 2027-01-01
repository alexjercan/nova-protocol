//! The keys a scenario names: in its message text, and on its keybind row.

use std::{collections::HashSet, sync::LazyLock};

use nova_hud::{
    hud_bindings,
    prelude::{interface_bindings, DOCK_VERBS},
};
use nova_input::prelude::{message_parts, InputBindings, MessagePart};
use nova_ship::prelude::{camera_bindings, flight_bindings, is_taught_key};

use super::LintIssue;
use crate::prelude::*;

/// Every action a key token may name. The lint has no world, so it reads the
/// default tables the plugins register.
static ACTIONS: LazyLock<InputBindings> = LazyLock::new(|| {
    InputBindings::from_actions(
        flight_bindings()
            .into_iter()
            .chain(camera_bindings())
            .chain(hud_bindings())
            .chain(scenario_bindings())
            .chain(interface_bindings()),
    )
});

/// Whether message text may name `action` in a key token.
pub fn is_message_key(action: &str) -> bool {
    is_taught_key(&ACTIONS, action)
}

/// Refuse message text with a broken token or an unknown action. `what` names
/// the text for the report.
pub(super) fn check_message_text(id: &str, what: &str, text: &str, issues: &mut Vec<LintIssue>) {
    let parts = match message_parts(text) {
        Ok(parts) => parts,
        Err(why) => {
            issues.push(LintIssue::error(id, format!("{what} {why}")));
            return;
        }
    };
    for part in parts {
        if let MessagePart::Key(action) = part {
            if !is_message_key(action) {
                issues.push(LintIssue::error(
                    id,
                    format!("{what} names the key of {action:?}, which is no action of the game"),
                ));
            }
        }
    }
}

/// Refuse a key list with an unknown or repeated verb, and a lesson level with
/// no keys: a lesson shows the ones it teaches. Any other scenario may list
/// none, which hides the row.
pub(super) fn check_scenario_keys(
    scenario: &ScenarioConfig,
    id: &str,
    issues: &mut Vec<LintIssue>,
) {
    let Some(keys) = &scenario.keys else {
        if scenario.role == ScenarioRole::Lesson {
            issues.push(LintIssue::error(
                id,
                "is a lesson level with no `keys`; list the keys it teaches, such as \
                 `keys: Some([\"DRIVE\", \"STOP\"])`"
                    .to_string(),
            ));
        }
        return;
    };
    if keys.is_empty() && scenario.role == ScenarioRole::Lesson {
        issues.push(LintIssue::error(
            id,
            "is a lesson level with an empty `keys` list; list the keys it teaches".to_string(),
        ));
    }
    check_ribbon_keys(keys, "keys", id, issues);
}

/// Refuse unknown or duplicate keys in an initial list or a ribbon action.
pub(super) fn check_ribbon_keys(
    keys: &[String],
    what: &str,
    id: &str,
    issues: &mut Vec<LintIssue>,
) {
    let mut seen = HashSet::new();
    for key in keys {
        if !DOCK_VERBS.contains(&key.as_str()) {
            issues.push(LintIssue::error(
                id,
                format!(
                    "{what} lists {key:?}, which is no key of the keybind row; the row has {}",
                    DOCK_VERBS.join(", ")
                ),
            ));
        } else if !seen.insert(key) {
            issues.push(LintIssue::error(id, format!("{what} lists {key} twice")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lint::fixtures::*;

    fn listed(role: ScenarioRole, keys: Option<&[&str]>) -> Vec<String> {
        let scenario = ScenarioConfig {
            role,
            keys: keys.map(|keys| keys.iter().map(ToString::to_string).collect()),
            ..with_world("range", ScenarioWorldType::void(&[]))
        };
        let mut issues = Vec::new();
        check_scenario_keys(&scenario, "range", &mut issues);
        issues.into_iter().map(|issue| issue.message).collect()
    }

    #[test]
    fn a_lesson_level_lists_known_keys_once() {
        use ScenarioRole::*;
        assert!(listed(Lesson, Some(&["DRIVE", "STOP"])).is_empty());
        assert!(listed(Chapter, None).is_empty());
        assert!(listed(Lesson, None)[0].contains("no `keys`"));
        assert!(listed(Lesson, Some(&[]))[0].contains("empty `keys` list"));
        assert!(listed(Chapter, Some(&[])).is_empty());
        assert!(listed(Lesson, Some(&["WARP"]))[0].contains("no key of the keybind row"));
        assert_eq!(
            listed(Lesson, Some(&["STOP", "STOP"])),
            ["keys lists STOP twice"]
        );
    }

    #[test]
    fn a_message_names_only_keys_the_game_has() {
        let found = |text: &str| {
            let mut issues = Vec::new();
            check_message_text("range", "the message", text, &mut issues);
            issues.len()
        };
        for action in [
            "main_drive",
            "free_look",
            "fire",
            "map_goto",
            "message_next",
        ] {
            assert_eq!(found(&format!("Press {{key:{action}}}.")), 0, "{action}");
        }
        assert_eq!(found("Move the {look}."), 0);
        assert_eq!(found("Press {key:warp}."), 1);
        assert_eq!(found("Press {key:warp."), 1);
    }
}
