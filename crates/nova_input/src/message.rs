//! Key tokens in player-facing text.
//!
//! A message, a lesson or a story line names a KEY by the action it is bound
//! to, never by its letter: `Hold {key:free_look} and look around.` The widget
//! that draws the line puts the keycap of the live binding there, so the text
//! stays true after a rebind and on a gamepad.
//!
//! This module only splits the text. Which picture a key gets is the HUD's.

/// The token that reads as the pointing device in use: `mouse`, or `stick`
/// while the player is on a gamepad.
const LOOK_TOKEN: &str = "look";

/// The tokens around the words that ARE the player's objective: `{goal}Leave the
/// belt.{/goal}`.
const GOAL_TOKEN: &str = "goal";
const GOAL_END_TOKEN: &str = "/goal";

/// What a key token starts with, inside the braces.
const KEY_PREFIX: &str = "key:";

/// One piece of a message, in reading order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessagePart<'a> {
    /// Words, as written.
    Words(&'a str),
    /// The key bound to this action: `{key:free_look}`.
    Key(&'a str),
    /// The pointing device in use: `{look}`.
    Look,
    /// The words of the objective start here: `{goal}`.
    Goal,
    /// The words of the objective end here: `{/goal}`.
    GoalEnd,
}

/// Split `text` into words and tokens.
///
/// # Errors
///
/// If a brace does not open or close a known token, or if the text does not
/// open and close at most one objective. The message names the fault, for the
/// lint to print.
pub fn message_parts(text: &str) -> Result<Vec<MessagePart<'_>>, String> {
    let mut parts = Vec::new();
    let mut goals = (0, 0);
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        let (words, token) = rest.split_at(at);
        if !words.is_empty() {
            parts.push(MessagePart::Words(words));
        }
        let Some((body, after)) = token
            .strip_prefix('{')
            .and_then(|token| token.split_once('}'))
        else {
            return Err(format!("has a brace with no partner in {text:?}"));
        };
        parts.push(match body.strip_prefix(KEY_PREFIX) {
            Some(action) if !action.is_empty() => MessagePart::Key(action),
            None if body == LOOK_TOKEN => MessagePart::Look,
            None if body == GOAL_TOKEN => {
                goals.0 += 1;
                MessagePart::Goal
            }
            None if body == GOAL_END_TOKEN => {
                goals.1 += 1;
                MessagePart::GoalEnd
            }
            _ => {
                return Err(format!(
                    "has the unknown token {{{body}}}; write {{key:<action>}}, {{look}} or \
                     {{goal}}words{{/goal}}"
                ))
            }
        });
        if goals.0 > 1 || goals.1 > goals.0 {
            return Err("has a {goal} or {/goal} with no partner, or more than one pair".into());
        }
        rest = after;
    }
    if !rest.is_empty() {
        parts.push(MessagePart::Words(rest));
    }
    if goals.0 != goals.1 {
        return Err("has a {goal} with no {/goal}".into());
    }
    Ok(parts)
}

/// The words of the objective in `text`, with their own key tokens: what stands
/// between `{goal}` and `{/goal}`. `None` for a text with no objective.
pub fn message_goal(text: &str) -> Option<&str> {
    let (_, goal) = text.split_once("{goal}")?;
    goal.split_once("{/goal}").map(|(goal, _)| goal.trim())
}

/// [`message_parts`], or the whole text as words when it does not split. For
/// the widgets: the lint refuses such a text, and a player who gets one from a
/// mod reads it as written.
pub fn message_parts_or_words(text: &str) -> Vec<MessagePart<'_>> {
    message_parts(text).unwrap_or_else(|_| vec![MessagePart::Words(text)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_splits_into_words_and_tokens() {
        assert_eq!(
            message_parts("Move the {look}, then hold {key:free_look}."),
            Ok(vec![
                MessagePart::Words("Move the "),
                MessagePart::Look,
                MessagePart::Words(", then hold "),
                MessagePart::Key("free_look"),
                MessagePart::Words("."),
            ])
        );
        assert_eq!(
            message_parts("No keys here."),
            Ok(vec![MessagePart::Words("No keys here.")])
        );
        assert_eq!(message_parts(""), Ok(vec![]));
    }

    #[test]
    fn the_words_of_the_objective_come_out_of_the_line() {
        let text = "You have control. {goal}Leave the belt.{/goal} Hold {key:main_drive}.";
        assert_eq!(message_goal(text), Some("Leave the belt."));
        assert!(message_parts(text).is_ok());
        assert_eq!(message_goal("You have control."), None);
    }

    #[test]
    fn a_broken_or_unknown_token_is_refused_and_still_reads() {
        for text in [
            "Hold {key:free_look",
            "Hold }",
            "Hold {key:}",
            "Hold {alt}",
            "{goal}Go",
            "Go{/goal}",
        ] {
            assert!(message_parts(text).is_err(), "{text}");
            assert_eq!(message_parts_or_words(text), vec![MessagePart::Words(text)]);
        }
    }
}
