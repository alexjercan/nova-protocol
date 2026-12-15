//! Prompt editing: typing and caret movement, submit, tab completion, history
//! recall and the parse refresh that keeps the prompt's status live.

use super::{
    state::{parsed_prompt, TerminalParseStatus, TerminalRow, TerminalRowKind, MAX_HISTORY},
    CommandTerminal,
};
use crate::{
    commands::{
        prelude::{
            command_spec, resolve_command_line, CommandClass, CommandError, CommandOutcome,
            CommandStatus,
        },
        CHEAT_TAG,
    },
    shell::{prelude::*, resolve_command},
};

/// One thing Tab can put on the prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Completion {
    /// The whole prompt line.
    line: String,
    /// Whether the line only leads to cheats. A noun that also opens a normal
    /// command (`credits`) is not one.
    cheat: bool,
}

impl Completion {
    /// The line as the candidate list prints it. The tag never reaches the
    /// prompt.
    fn listed(&self) -> String {
        if self.cheat {
            format!("{} {CHEAT_TAG}", self.line)
        } else {
            self.line.clone()
        }
    }
}

/// The semantic result of a [`CommandTerminal::submit`], so the bevy layer can
/// pick the sound cue without the pure model knowing about audio.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TerminalSubmitOutcome {
    /// An empty prompt line - no command, no cue.
    Empty,
    /// A command ran and produced output/state (help, clear, log, ...).
    Ran,
    /// A command failed (unknown, or arguments where none are allowed).
    Errored,
    /// A command was parsed and handed to the dispatcher. Its
    /// rows and its ok/error cue belong to the dispatcher's result, one system
    /// later in the same frame - the submit itself decided nothing.
    Dispatched,
}

impl CommandTerminal {
    /// Insert typed text at the caret (control characters are filtered out).
    pub fn insert_text(&mut self, text: &str) {
        for ch in text.chars().filter(|ch| !ch.is_control()) {
            self.prompt.insert(self.cursor, ch);
            self.cursor += ch.len_utf8();
        }
        self.after_edit();
    }

    /// Delete the character before the caret.
    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        if let Some((idx, _)) = self.prompt[..self.cursor].char_indices().last() {
            self.prompt.drain(idx..self.cursor);
            self.cursor = idx;
        }
        self.after_edit();
    }

    /// Delete the character at the caret.
    pub fn delete(&mut self) {
        if self.cursor >= self.prompt.len() {
            return;
        }
        let end = self.prompt[self.cursor..]
            .char_indices()
            .nth(1)
            .map(|(offset, _)| self.cursor + offset)
            .unwrap_or(self.prompt.len());
        self.prompt.drain(self.cursor..end);
        self.after_edit();
    }

    /// Move the caret one character left.
    pub fn move_cursor_left(&mut self) {
        if self.cursor == 0 {
            return;
        }
        if let Some((idx, _)) = self.prompt[..self.cursor].char_indices().last() {
            self.cursor = idx;
        }
    }

    /// Move the caret one character right.
    pub fn move_cursor_right(&mut self) {
        if self.cursor >= self.prompt.len() {
            return;
        }
        self.cursor = self.prompt[self.cursor..]
            .char_indices()
            .nth(1)
            .map(|(offset, _)| self.cursor + offset)
            .unwrap_or(self.prompt.len());
    }

    /// Put the caret at the start of the line (Home, Ctrl+A).
    pub fn move_cursor_to_start(&mut self) {
        self.cursor = 0;
    }

    /// Put the caret at the end of the line (End, Ctrl+E).
    pub fn move_cursor_to_end(&mut self) {
        self.cursor = self.prompt.len();
    }

    /// Cut everything before the caret (Ctrl+U).
    ///
    /// Nothing is kept to paste back. A kill ring is a second clipboard for a
    /// prompt that is one line long, and the line it cut is one Up-arrow away
    /// in the history the moment it was submitted.
    pub fn kill_to_start(&mut self) {
        if self.cursor == 0 {
            return;
        }
        self.prompt.drain(..self.cursor);
        self.cursor = 0;
        self.after_edit();
    }

    /// Cut everything from the caret to the end of the line (Ctrl+K).
    pub fn kill_to_end(&mut self) {
        if self.cursor >= self.prompt.len() {
            return;
        }
        self.prompt.truncate(self.cursor);
        self.after_edit();
    }

    /// What every prompt mutation ends with: the history recall and the
    /// completion cycle both describe a line the player has now changed.
    fn after_edit(&mut self) {
        self.history_cursor = None;
        self.cycle_stem = None;
        self.refresh_parse();
    }

    /// Run the current prompt line, appending output to the scrollback and
    /// returning what kind of command ran.
    ///
    /// One parser, one dispatcher. Anything answerable from the catalog is
    /// answered here; everything else is queued for the dispatcher, which is
    /// the same seam the process channel pushes into.
    pub fn submit(&mut self) -> TerminalSubmitOutcome {
        let command_line = self.prompt().trim().to_string();
        if command_line.is_empty() {
            self.reset_prompt();
            return TerminalSubmitOutcome::Empty;
        }

        let prefix = self.prompt_prefix();
        self.push_row(TerminalRow {
            kind: TerminalRowKind::Input,
            text: format!("{prefix}{command_line}"),
        });
        self.push_history(command_line.clone());
        self.history_cursor = None;
        self.cycle_stem = None;

        let outcome = match resolve_command_line(&command_line, self.command_specs()) {
            CommandOutcome::Answer(result) => {
                let errored = result.status != CommandStatus::Ok;
                self.extend_scrollback(result.rows);
                if errored {
                    TerminalSubmitOutcome::Errored
                } else {
                    TerminalSubmitOutcome::Ran
                }
            }
            // Shell control never reaches the dispatcher: the terminal owns
            // the screen, so it acts here and the channel refuses these two
            // outright rather than acknowledging a screen it does not have.
            CommandOutcome::Invoke(invocation) if invocation.name == "clear" => {
                self.replace_scrollback(Vec::new());
                // The introduction is re-staged against the world as it is NOW,
                // which is the point of clearing after loading a scenario.
                self.rearm_command_intro();
                TerminalSubmitOutcome::Ran
            }
            CommandOutcome::Invoke(invocation) if invocation.name == "close" => {
                self.pending_close = true;
                TerminalSubmitOutcome::Ran
            }
            CommandOutcome::Invoke(invocation) => {
                self.pending_commands.push_back(invocation);
                TerminalSubmitOutcome::Dispatched
            }
        };

        self.reset_prompt();
        outcome
    }

    /// Tab completion that CYCLES through the matches instead of locking onto the
    /// common prefix (PoC `completeInput`): the first Tab on an ambiguous stem
    /// lists the matches into the scrollback and jumps to the first, and repeat
    /// presses cycle through them. The cycle is keyed on the original stem
    /// (`cycle_stem`) so it survives the prompt being rewritten to a match,
    /// and is reset by any prompt edit. Returns whether a match was applied (so the
    /// caller can play the autocomplete tick only when something happened).
    pub fn complete(&mut self) -> bool {
        // The stem is the original typed text; while cycling it is preserved so
        // each Tab re-matches against it rather than the completed value.
        let cycling = self.cycle_stem.is_some();
        let stem = self
            .cycle_stem
            .clone()
            .unwrap_or_else(|| self.prompt.clone());
        let matches = self.completions(&stem);
        if matches.is_empty() {
            return false;
        }
        // The first Tab on an ambiguous stem lists the candidates (PoC prints the
        // match row before jumping to the first match).
        if matches.len() > 1 && !cycling {
            self.push_row(TerminalRow {
                kind: TerminalRowKind::Dim,
                text: matches
                    .iter()
                    .map(Completion::listed)
                    .collect::<Vec<_>>()
                    .join("   "),
            });
        }
        let index = if cycling {
            (self.cycle_index + 1) % matches.len()
        } else {
            0
        };
        self.cycle_stem = Some(stem);
        self.cycle_index = index;
        self.prompt.clone_from(&matches[index].line);
        self.cursor = self.prompt.len();
        self.refresh_parse();
        true
    }

    /// Completion candidates for `stem`: what each command's form accepts under
    /// the caret, and the universal sub-verbs. Drives Tab completion and the
    /// inline ghost, so both understand arguments, not just names.
    ///
    /// Which POSITION is being typed follows the caret: a stem ending in a
    /// space starts a new word, anything else is still editing the last one.
    fn completions(&self, stem: &str) -> Vec<Completion> {
        let mut settled: Vec<&str> = stem.split_whitespace().collect();
        let partial = if stem.ends_with(char::is_whitespace) {
            ""
        } else {
            settled.pop().unwrap_or("")
        };
        let prefix: String = settled.iter().map(|word| format!("{word} ")).collect();
        let mut found: Vec<Completion> = self
            .command_specs()
            .iter()
            .flat_map(|spec| {
                let cheat = command_spec(spec.name)
                    .is_some_and(|command| command.class == CommandClass::Cheat);
                self.form_completions(spec, &settled, partial)
                    .into_iter()
                    .map(move |tail| (tail, cheat))
            })
            .map(|(tail, cheat)| Completion {
                line: format!("{prefix}{tail}"),
                cheat,
            })
            .collect();
        // The live values live in a `HashMap`, so candidates arrive in a
        // per-process random order and Tab would cycle differently between runs.
        // Sorting is also what makes the dedup below a single pass. A normal
        // command sorts before a cheat on the same line, so it is the one kept.
        found.sort_unstable_by(|left, right| {
            (&left.line, left.cheat).cmp(&(&right.line, right.cheat))
        });
        found.dedup_by(|next, kept| next.line == kept.line);
        found
    }

    /// What can follow the `settled` words in one command's form, starting
    /// with `partial`. Empty when the settled words do not fit the form.
    fn form_completions(
        &self,
        spec: &TerminalCommandSpec,
        settled: &[&str],
        partial: &str,
    ) -> Vec<String> {
        // The argument typed last. A live set may be scoped by it, so
        // `section <ship> <TAB>` offers that ship's sections.
        let mut scope: Option<&str> = None;
        for (at, word) in settled.iter().enumerate() {
            match spec.form.get(at) {
                Some(CommandWord::Word(expected)) if expected == word => {}
                Some(CommandWord::Need(_) | CommandWord::May(_)) => scope = Some(word),
                // Every word left is one value, so what is settled of it
                // narrows the candidates and only the last word is added.
                Some(CommandWord::Rest(arg) | CommandWord::NeedRest(arg)) => {
                    let typed = settled[at..].join(" ");
                    return self
                        .argument_values(*arg, scope, &format!("{typed} {partial}"))
                        .into_iter()
                        .map(|value| value[typed.len() + 1..].to_string())
                        .collect();
                }
                Some(CommandWord::Word(_)) | None => return Vec::new(),
            }
        }
        let mut tails = match spec.form.get(settled.len()) {
            Some(CommandWord::Word(word)) if word.starts_with(partial) => {
                // Words with no argument between them complete together.
                let run: Vec<&str> = spec.form[settled.len()..]
                    .iter()
                    .map_while(|word| word.literal())
                    .collect();
                vec![run.join(" ")]
            }
            Some(word) => word
                .arg()
                .map(|arg| self.argument_values(arg, scope, partial))
                .unwrap_or_default(),
            None => Vec::new(),
        };
        // Only offer sub-verbs once the player is past the command's own
        // words, so top-level completion stays clean.
        if !settled.is_empty() && spec.leading_words().eq(settled.iter().copied()) {
            // A leading `-` means the player is typing a flag, so complete the
            // flag forms; otherwise complete the word forms.
            let verbs: &[&str] = if partial.starts_with('-') {
                &["-h", "--help", "-v", "--version"]
            } else {
                &["help", "version"]
            };
            tails.extend(
                verbs
                    .iter()
                    .filter(|verb| verb.starts_with(partial))
                    .map(|verb| (*verb).to_string()),
            );
        }
        tails
    }

    /// The values `arg` accepts that start with `partial`: the catalog's own
    /// closed set, or the live set published for its token. A set scoped by
    /// the argument before it (`section:interceptor`) comes first; the bare
    /// token is the fallback.
    fn argument_values(&self, arg: CommandArg, scope: Option<&str>, partial: &str) -> Vec<String> {
        let live = arg
            .live_token()
            .and_then(|token| {
                scope
                    .and_then(|scope| self.live_values.get(&format!("{token}:{scope}")))
                    .or_else(|| self.live_values.get(token))
            })
            .map(Vec::as_slice)
            .unwrap_or_default();
        let partial = partial.to_ascii_lowercase();
        arg.words()
            .iter()
            .map(|word| (*word).to_string())
            .chain(live.iter().cloned())
            // Case-insensitive, so `hu` reaches `HULL-3`.
            .filter(|candidate| candidate.to_ascii_lowercase().starts_with(&partial))
            .collect()
    }

    /// Record a submitted command line, skipping an immediate repeat and
    /// dropping the oldest entries past [`MAX_HISTORY`].
    fn push_history(&mut self, command_line: String) {
        if self.history.last() == Some(&command_line) {
            return;
        }
        self.history.push(command_line);
        let excess = self.history.len().saturating_sub(MAX_HISTORY);
        if excess > 0 {
            self.history.drain(..excess);
        }
    }

    /// Recall the previous command from history into the prompt.
    pub fn history_previous(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next = match self.history_cursor {
            Some(cursor) if cursor > 0 => cursor - 1,
            Some(cursor) => cursor,
            None => self.history.len() - 1,
        };
        self.set_history_cursor(next);
    }

    /// Advance to the next history entry, clearing the prompt past the end.
    pub fn history_next(&mut self) {
        let Some(cursor) = self.history_cursor else {
            return;
        };
        if cursor + 1 >= self.history.len() {
            self.history_cursor = None;
            self.cycle_stem = None;
            self.prompt.clear();
            self.cursor = 0;
            self.refresh_parse();
            return;
        }
        self.set_history_cursor(cursor + 1);
    }

    /// Re-evaluate the prompt's parse status and completion hint.
    pub fn refresh_parse(&mut self) {
        let trimmed = parsed_prompt(&self.prompt).to_string();
        self.completion_cheat = false;
        if trimmed.is_empty() {
            self.parse_status = TerminalParseStatus::Empty;
            self.completion_hint = Some("type help".to_string());
            return;
        }
        let commands = self.command_specs();
        let resolved = resolve_command(&trimmed, commands);
        let (status, hint) = match CommandError::from_resolved(&resolved) {
            // A full command, or a `<command> help` / `<command> version`
            // request - all valid input.
            None => (TerminalParseStatus::Valid, None),
            // A line that did not resolve - unless it is still a prefix of a
            // LONGER line (`graphics me` toward `graphics medium`), in which
            // case it is a valid prefix and the completion is the hint, not
            // an error.
            //
            // The hint is the error's OWN one-line form, so what the caret says
            // while typing and what Enter prints cannot drift apart.
            Some(error) => match self.completion_past(&trimmed) {
                Some(completion) => {
                    self.completion_cheat = completion.cheat;
                    (TerminalParseStatus::ValidPrefix, Some(completion.line))
                }
                None => (TerminalParseStatus::Invalid, error.hint),
            },
        };
        self.parse_status = status;
        self.completion_hint = hint;
    }

    /// The first completion that adds to `stem`: the target while the player is
    /// still typing a word.
    fn completion_past(&self, stem: &str) -> Option<Completion> {
        self.completions(stem)
            .into_iter()
            .find(|completion| completion.line != stem)
    }

    /// Clear the prompt line and its completion cycle (leaving the scrollback and
    /// history intact).
    pub fn reset_prompt(&mut self) {
        self.prompt.clear();
        self.cursor = 0;
        self.cycle_stem = None;
        self.refresh_parse();
    }

    /// Put the history entry at `cursor` on the prompt.
    fn set_history_cursor(&mut self, cursor: usize) {
        self.history_cursor = Some(cursor);
        self.cycle_stem = None;
        self.prompt = self.history[cursor].clone();
        self.cursor = self.prompt.len();
        self.refresh_parse();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        commands::{live, prelude::CommandClass},
        terminal::{
            fixtures::type_text,
            prompt_completion_ghost,
            state::{MAX_HISTORY, MAX_SCROLLBACK_ROWS},
        },
    };

    #[test]
    fn terminal_prompt_edits_and_navigates_history() {
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "help");
        terminal.move_cursor_left();
        terminal.backspace();
        type_text(&mut terminal, "ar");
        terminal.delete();
        assert_eq!(terminal.prompt(), "hear");
        assert_eq!(terminal.cursor(), 4);

        terminal.submit();
        type_text(&mut terminal, "clear");
        terminal.submit();
        terminal.history_previous();
        assert_eq!(terminal.prompt(), "clear");
        terminal.history_previous();
        assert_eq!(terminal.prompt(), "hear");
        terminal.history_next();
        assert_eq!(terminal.prompt(), "clear");
    }
    /// The caret jumps a typo does not need a walk to reach: Home / End and
    /// their Ctrl+A / Ctrl+E chords are the same two moves, and a kill takes
    /// the half of the line the caret is not on.
    #[test]
    fn the_prompt_jumps_and_kills_by_the_line_not_the_character() {
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "section patrol_picket hull");

        terminal.move_cursor_to_start();
        assert_eq!(terminal.cursor(), 0);
        terminal.move_cursor_to_end();
        assert_eq!(terminal.cursor(), "section patrol_picket hull".len());

        terminal.move_cursor_to_start();
        type_text(&mut terminal, "x");
        terminal.kill_to_start();
        assert_eq!(
            terminal.prompt(),
            "section patrol_picket hull",
            "the typo alone is cut"
        );
        assert_eq!(terminal.cursor(), 0);

        type_text(&mut terminal, "run ");
        terminal.kill_to_end();
        assert_eq!(terminal.prompt(), "run ", "and the rest of the line goes");
        assert_eq!(terminal.cursor(), "run ".len());
    }

    /// A kill on a line with nothing to cut on that side leaves the line alone
    /// rather than clearing it.
    #[test]
    fn a_kill_with_nothing_on_that_side_of_the_caret_does_nothing() {
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "log");

        terminal.kill_to_end();
        assert_eq!(terminal.prompt(), "log", "the caret is already at the end");
        terminal.move_cursor_to_start();
        terminal.kill_to_start();
        assert_eq!(terminal.prompt(), "log", "and now at the start");
    }
    #[test]
    fn terminal_unknown_command_suggests_nearest_match() {
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "hlep");

        assert_eq!(terminal.parse_status(), TerminalParseStatus::Invalid);
        assert_eq!(terminal.completion_hint(), Some("did you mean help?"));

        terminal.submit();
        // Shell-style rows: the error line, the suggestion, then a pointer at help.
        let rows: Vec<(TerminalRowKind, &str)> = terminal
            .scrollback()
            .iter()
            .map(|row| (row.kind, row.text.as_str()))
            .collect();
        assert!(rows.contains(&(TerminalRowKind::Error, "command not found: hlep")));
        assert!(rows.contains(&(TerminalRowKind::Warn, "did you mean help?")));
        assert!(rows.contains(&(TerminalRowKind::Dim, "Type 'help' for a list of commands.")));
    }

    #[test]
    fn terminal_unknown_command_without_suggestion_points_at_help() {
        // A command far from every builtin gets no did-you-mean, but still the
        // shell-style not-found line and the pointer at `help`.
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "xyzzy");
        terminal.submit();
        let rows: Vec<(TerminalRowKind, &str)> = terminal
            .scrollback()
            .iter()
            .map(|row| (row.kind, row.text.as_str()))
            .collect();
        assert!(rows.contains(&(TerminalRowKind::Error, "command not found: xyzzy")));
        assert!(
            !rows
                .iter()
                .any(|(_, text)| text.starts_with("did you mean")),
            "xyzzy is too far from any command to suggest one",
        );
        assert!(rows.contains(&(TerminalRowKind::Dim, "Type 'help' for a list of commands.")));
    }
    #[test]
    fn terminal_rejects_unexpected_command_arguments() {
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "status garbage");
        assert_eq!(terminal.parse_status(), TerminalParseStatus::Invalid);
        assert_eq!(
            terminal.completion_hint(),
            Some("status: unexpected 'garbage'")
        );
        terminal.submit();
        // A shell-style `command: reason` line, followed by the command's usage
        // block (so the player sees how to use it).
        assert!(
            terminal
                .scrollback()
                .iter()
                .any(|row| row.text == "status: unexpected 'garbage'"),
            "the rejection names the command and reason",
        );
        assert!(
            terminal
                .scrollback()
                .iter()
                .any(|row| row.text == "Usage: status"),
            "the rejection is followed by the command's usage",
        );

        type_text(&mut terminal, "clear garbage");
        terminal.submit();
        assert!(
            !terminal.scrollback().is_empty(),
            "clear with unexpected arguments reports an error instead of clearing scrollback"
        );
        assert!(
            terminal
                .scrollback()
                .iter()
                .any(|row| row.text == "clear: unexpected 'garbage'"),
            "clear rejects its argument with a reason",
        );
    }

    /// The prompt hint is the error's own sentence, so a bad word is named
    /// under the caret and not only after Enter.
    #[test]
    fn the_prompt_hint_names_a_bad_word_before_enter() {
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "ammo a refill b c");
        assert_eq!(terminal.parse_status(), TerminalParseStatus::Invalid);
        assert_eq!(
            terminal.completion_hint(),
            Some("ammo refill: unexpected 'c'"),
        );
    }

    /// Tab lists ambiguous matches on the first press and cycles through them on
    /// repeats, resetting the cycle on any edit.
    #[test]
    fn tab_cycles_ambiguous_completions() {
        let mut terminal = CommandTerminal::default();
        // Four catalog names share the `se` stem.
        terminal.insert_text("se");

        // First Tab lists the matches (sorted) and jumps to the first.
        assert!(terminal.complete());
        assert_eq!(
            terminal.scrollback().last().map(|row| row.text.as_str()),
            Some("section   sections   sell   settings"),
            "the first Tab on an ambiguous stem lists the matches",
        );
        assert_eq!(terminal.prompt(), "section");

        // Repeat presses cycle through the rest, then wrap.
        terminal.complete();
        assert_eq!(terminal.prompt(), "sections");
        terminal.complete();
        assert_eq!(terminal.prompt(), "sell");
        terminal.complete();
        assert_eq!(terminal.prompt(), "settings");
        terminal.complete();
        assert_eq!(
            terminal.prompt(),
            "section",
            "cycling wraps back to the first match"
        );

        // The match list is printed once, not on every cycle press.
        let listings = terminal
            .scrollback()
            .iter()
            .filter(|row| row.text == "section   sections   sell   settings")
            .count();
        assert_eq!(listings, 1);

        // Any edit resets the cycle (PoC `resetCycle`).
        terminal.insert_text("x");
        assert!(terminal.cycle_stem.is_none(), "editing resets the cycle");
    }

    /// Live argument values come out of a `HashMap`, so without an explicit
    /// order the Tab cycle differs between processes. The matches are sorted and
    /// deduplicated, so the same stem always cycles the same way.
    #[test]
    fn completion_matches_are_sorted_and_deduplicated() {
        let mut terminal = CommandTerminal::default();
        terminal.merge_live_values([(
            live::SHIP,
            vec![
                "patrol_picket".to_string(),
                "interceptor".to_string(),
                // A duplicate candidate must not become a duplicate Tab stop.
                "interceptor".to_string(),
            ],
        )]);

        let matches = terminal.completions("sections ");
        let lines: Vec<&str> = matches.iter().map(|it| it.line.as_str()).collect();
        assert_eq!(
            lines,
            [
                // The universal sub-verbs are offered past the command name too.
                "sections help",
                "sections interceptor",
                "sections patrol_picket",
                "sections version",
            ],
        );
    }

    /// Completion follows the CARET, not the command: the second argument
    /// completes from the second argument's set, and a live set scoped to the
    /// ship already typed offers that ship's sections alone.
    #[test]
    fn the_argument_under_the_caret_is_what_completes() {
        let mut terminal = CommandTerminal::default();
        terminal.merge_live_values([
            (
                live::SHIP.to_string(),
                vec!["interceptor".to_string(), "patrol_picket".to_string()],
            ),
            (
                format!("{}:interceptor", live::SECTION),
                vec!["hull_front".to_string(), "pdc_aft_port".to_string()],
            ),
            (
                format!("{}:patrol_picket", live::SECTION),
                vec!["pdc_aft_port".to_string()],
            ),
        ]);

        // First position: the ships.
        type_text(&mut terminal, "section patrol_p");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "section patrol_picket");

        // Second position: only THAT ship's sections, and the settled first
        // argument is kept.
        terminal.reset_prompt();
        type_text(&mut terminal, "section interceptor hu");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "section interceptor hull_front");

        // The picket carries no `hull_front`, so nothing completes there.
        terminal.reset_prompt();
        type_text(&mut terminal, "section patrol_picket hu");
        assert!(!terminal.complete());

        // The ship scopes a section past a fixed word too.
        terminal.reset_prompt();
        type_text(&mut terminal, "ammo interceptor refill hu");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "ammo interceptor refill hull_front");
    }

    /// The operation after a target completes, and a cheat is tagged where the
    /// candidates are listed and in the ghost - never on the prompt.
    #[test]
    fn a_cheat_completion_is_tagged_off_the_prompt() {
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "ch");
        assert_eq!(prompt_completion_ghost(&terminal), "eats enable [CHEAT]");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "cheats enable");
        assert_eq!(
            terminal.scrollback().last().map(|row| row.text.as_str()),
            Some("cheats enable [CHEAT]   cheats status"),
        );

        terminal.reset_prompt();
        type_text(&mut terminal, "credits @player ");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "credits @player add");
        assert_eq!(
            terminal.scrollback().last().map(|row| row.text.as_str()),
            Some("credits @player add [CHEAT]   credits @player set [CHEAT]"),
        );

        // `credits` is a read before it is a cheat.
        let credits = terminal.completions("cred");
        assert_eq!(credits.len(), 1);
        assert_eq!(credits[0].listed(), "credits");
    }

    /// A closed argument set lives in the catalog, so it completes with no
    /// world at all.
    #[test]
    fn a_catalog_argument_completes_without_a_world() {
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "graphics me");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "graphics medium");
    }

    /// `help <TAB>` names commands, and a command name is several words, so it
    /// is matched against the whole tail rather than the last word.
    #[test]
    fn help_completes_whole_multi_word_command_names() {
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "help ammo re");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "help ammo refill");
    }

    /// `clear` and `close` control the SCREEN, which only the emulator has, so
    /// they never reach the dispatcher.
    #[test]
    fn shell_control_is_answered_by_the_emulator_not_the_dispatcher() {
        let mut terminal = CommandTerminal::default();
        terminal.extend_scrollback(vec![TerminalRow {
            kind: TerminalRowKind::Output,
            text: "old".to_string(),
        }]);

        type_text(&mut terminal, "clear");
        assert_eq!(terminal.submit(), TerminalSubmitOutcome::Ran,);
        assert!(!terminal.has_pending_command(), "clear is not dispatched");
        assert!(terminal.scrollback().is_empty(), "the transcript is gone");
        assert!(
            !terminal.is_revealed(),
            "the introduction is re-armed against the world as it is now",
        );

        type_text(&mut terminal, "close");
        assert_eq!(terminal.submit(), TerminalSubmitOutcome::Ran,);
        assert!(!terminal.has_pending_command(), "close is not dispatched");
        assert!(terminal.has_pending_close());
    }

    /// Two commands submitted before the dispatcher runs both reach it: the
    /// process channel can stage two Enters on one tick.
    #[test]
    fn two_submits_in_one_frame_both_reach_the_dispatcher() {
        let mut terminal = CommandTerminal::default();
        for line in ["ships", "status"] {
            type_text(&mut terminal, line);
            terminal.submit();
        }
        assert_eq!(
            terminal.take_pending_command().map(|it| it.name),
            Some("ships")
        );
        assert_eq!(
            terminal.take_pending_command().map(|it| it.name),
            Some("status")
        );
        assert!(terminal.take_pending_command().is_none());
    }

    /// History is bounded and never records an immediate repeat, so Up-arrow
    /// stays usable after a long session of the same command.
    #[test]
    fn history_is_bounded_and_skips_repeats() {
        let mut terminal = CommandTerminal::default();
        for _ in 0..3 {
            type_text(&mut terminal, "help");
            terminal.submit();
        }
        assert_eq!(
            terminal.history,
            vec!["help".to_string()],
            "a repeat of the last entry is not recorded again",
        );

        // Alternating lines are all distinct entries, so only the cap can trim.
        for index in 0..MAX_HISTORY + 20 {
            type_text(&mut terminal, &format!("help {index}"));
            terminal.submit();
        }
        assert_eq!(terminal.history.len(), MAX_HISTORY);
        assert_eq!(
            terminal.history.last().map(String::as_str),
            Some(format!("help {}", MAX_HISTORY + 19).as_str()),
            "the newest entry survives; the oldest are dropped",
        );
    }

    /// The scrollback is bounded, and its revision changes only when the ROWS
    /// change - the UI rebuilds one entity per row off that counter, so a caret
    /// move must not move it.
    #[test]
    fn scrollback_is_bounded_and_revisioned() {
        let mut terminal = CommandTerminal::default();
        let before = terminal.scrollback_revision();
        terminal.insert_text("help");
        terminal.move_cursor_left();
        assert_eq!(
            terminal.scrollback_revision(),
            before,
            "prompt edits do not touch the scrollback",
        );

        terminal.submit();
        assert_ne!(terminal.scrollback_revision(), before);

        for index in 0..MAX_SCROLLBACK_ROWS {
            terminal.extend_scrollback([TerminalRow {
                kind: TerminalRowKind::Output,
                text: format!("row {index}"),
            }]);
        }
        assert_eq!(terminal.scrollback().len(), MAX_SCROLLBACK_ROWS);
        assert_eq!(
            terminal.scrollback().last().map(|row| row.text.as_str()),
            Some(format!("row {}", MAX_SCROLLBACK_ROWS - 1).as_str()),
            "the newest rows survive the cap",
        );
    }

    /// The Command shell answers catalog questions itself and queues everything
    /// that needs the live game, with the class the catalog documented.
    #[test]
    fn help_is_answered_and_world_commands_are_queued() {
        let mut terminal = CommandTerminal::default();

        type_text(&mut terminal, "help");
        assert_eq!(terminal.submit(), TerminalSubmitOutcome::Ran,);
        assert!(
            terminal.take_pending_command().is_none(),
            "help is answered from the catalog; the dispatcher never sees it",
        );
        assert!(terminal
            .scrollback()
            .iter()
            .any(|row| row.text.contains("commands in")));

        type_text(&mut terminal, "ammo player_ship infinite on");
        assert_eq!(terminal.submit(), TerminalSubmitOutcome::Dispatched,);
        let queued = terminal
            .take_pending_command()
            .expect("queued for dispatch");
        assert_eq!(queued.name, "ammo infinite");
        assert_eq!(queued.class, CommandClass::Cheat);
        assert_eq!(queued.args, ["player_ship", "on"]);

        // A typo is an error in the shell, and nothing reaches the dispatcher.
        type_text(&mut terminal, "ammoo");
        assert_eq!(terminal.submit(), TerminalSubmitOutcome::Errored,);
        assert!(terminal.take_pending_command().is_none());
    }

    /// The Command shell completes against its own catalog, so a half-typed
    /// cheat ghosts toward the real command and Tab finishes it.
    #[test]
    fn completion_runs_against_the_catalog() {
        let mut terminal = CommandTerminal::default();
        type_text(&mut terminal, "cheats en");
        assert_eq!(terminal.parse_status(), TerminalParseStatus::ValidPrefix);
        assert_eq!(prompt_completion_ghost(&terminal), "able [CHEAT]");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "cheats enable");

        // `log` is a catalog word now that the flight log prints here.
        terminal.reset_prompt();
        type_text(&mut terminal, "log");
        assert_eq!(terminal.parse_status(), TerminalParseStatus::Valid);
    }
}
