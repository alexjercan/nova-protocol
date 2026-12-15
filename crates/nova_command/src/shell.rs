//! Shell command language: the typed forms the matcher reads, and the
//! matcher and typo suggestions that turn a typed line into a resolved command
//! or an error.
//!
//! Every command is a [`TerminalCommandSpec`], flattened from the
//! [`crate::commands::COMMAND_CATALOG`]; this module only matches a typed line
//! against a flat slice of specs. A command is one FORM: its own sequence of
//! fixed words and argument slots. `credits [target]` and
//! `credits <target> add <amount>` are two commands, so a line reaches its
//! permission class before anything runs.

/// What one argument POSITION accepts. Tab completion reads this to answer
/// with values of the right kind instead of command names.
///
/// A closed set is answerable from the catalog alone. A live set is named by a
/// token, and the layer that owns the world fills it in through
/// [`CommandTerminal::merge_live_values`]: this crate stays a leaf, so it learns
/// that an argument is a `"ship"` without ever learning what a ship is.
///
/// [`CommandTerminal::merge_live_values`]: crate::terminal::CommandTerminal::merge_live_values
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandArg {
    /// A closed set of words (`on`, `off`), complete from the catalog alone.
    Words(&'static [&'static str]),
    /// A set only the live world knows, published under this token.
    Live(&'static str),
    /// A free value - a number, a name nothing can enumerate.
    Free,
}

impl CommandArg {
    /// The words this position accepts from the catalog alone, if it is closed.
    pub fn words(self) -> &'static [&'static str] {
        match self {
            CommandArg::Words(words) => words,
            CommandArg::Live(_) | CommandArg::Free => &[],
        }
    }

    /// The live token this position reads its values from, if it has one.
    pub fn live_token(self) -> Option<&'static str> {
        match self {
            CommandArg::Live(token) => Some(token),
            CommandArg::Words(_) | CommandArg::Free => None,
        }
    }
}

/// One position of a command's typed form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandWord {
    /// This exact word.
    Word(&'static str),
    /// An argument the command cannot run without.
    Need(CommandArg),
    /// An argument the command runs without. Only arguments follow it.
    May(CommandArg),
    /// Every word left, none included, as the words of one value. Always the
    /// last position: `help [command]` takes a name of several words.
    Rest(CommandArg),
    /// Every word left, at least one, as the words of one value. Always the
    /// last position: `buy <count> <item>` takes a name of several words.
    NeedRest(CommandArg),
}

impl CommandWord {
    /// The fixed word here, or `None` at an argument.
    pub fn literal(self) -> Option<&'static str> {
        match self {
            CommandWord::Word(word) => Some(word),
            CommandWord::Need(_)
            | CommandWord::May(_)
            | CommandWord::Rest(_)
            | CommandWord::NeedRest(_) => None,
        }
    }

    /// The argument here, or `None` at a fixed word.
    pub fn arg(self) -> Option<CommandArg> {
        match self {
            CommandWord::Word(_) => None,
            CommandWord::Need(arg)
            | CommandWord::May(arg)
            | CommandWord::Rest(arg)
            | CommandWord::NeedRest(arg) => Some(arg),
        }
    }
}

/// A command as the matcher and the pure terminal see it. Produced by
/// flattening the catalog.
#[derive(Debug, Clone, Copy)]
pub struct TerminalCommandSpec {
    /// The command name: the fixed words of the form (`help`, `ammo refill`).
    pub name: &'static str,
    /// One-line summary for `help` and completion.
    pub summary: &'static str,
    /// What is typed, position by position.
    pub form: &'static [CommandWord],
}

impl TerminalCommandSpec {
    /// The fixed words the form opens with, before its first argument.
    pub(crate) fn leading_words(&self) -> impl Iterator<Item = &'static str> {
        self.form.iter().map_while(|word| word.literal())
    }
}

/// Whether a word is a help flag (`help`, `-h`, `--help`), so any command can be
/// asked for its own usage with `<command> help`.
pub(crate) fn is_help_flag(word: &str) -> bool {
    matches!(word, "help" | "-h" | "--help")
}

/// Whether a word is a version flag (`version`, `-v`, `--version`), so any command
/// answers `<command> version` - the universal sub-verb, next to `help`.
pub(crate) fn is_version_flag(word: &str) -> bool {
    matches!(word, "version" | "-v" | "--version")
}

/// The outcome of matching a command line against the registered commands.
/// The two error variants mirror a shell's `command: reason` and
/// `command not found`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedCommand {
    /// A line that fills one form.
    Run {
        /// The matched command name.
        name: &'static str,
        /// The words in the form's argument positions, in order. The form's
        /// fixed words are not repeated here.
        args: Vec<String>,
    },
    /// `<command> help` (or `-h`/`--help`): show that command's own usage.
    Usage {
        /// The fixed words typed before the flag.
        topic: String,
    },
    /// `<command> version` (or `-v`/`--version`): show the version.
    Version,
    /// A line that opens like at least one form and fills none.
    Malformed {
        /// The nearest form's name, or the first word when several forms are
        /// equally near.
        name: &'static str,
        /// The word no form accepts where it stands, or `None` when the line
        /// stopped early.
        stray: Option<String>,
        /// The nearest forms' names, in catalog order. Never empty.
        forms: Vec<&'static str>,
    },
    /// No form opens with the first word.
    Unknown {
        /// The offending first word.
        command: String,
        /// The nearest first word, if one is close enough.
        suggestion: Option<&'static str>,
    },
}

/// How far a line got through one form. Ordered: a filled form beats one the
/// line stopped inside, which beats one it broke, and a later break beats an
/// earlier one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FormEnd {
    /// The word at this index does not fit.
    Stray(usize),
    /// The line ended before the form did.
    Short,
    /// The line fills the form.
    Run,
}

/// Walk `words` through `form`: how many fixed words they met, where they
/// ended, and the argument words.
fn match_form<'a>(form: &[CommandWord], words: &[&'a str]) -> (usize, FormEnd, Vec<&'a str>) {
    let (mut met, mut args, mut at) = (0, Vec::new(), 0);
    for position in form {
        let typed = words.get(at).copied();
        match (position, typed) {
            (CommandWord::Word(word), Some(typed)) if *word == typed => met += 1,
            (CommandWord::Word(_), Some(_)) => return (met, FormEnd::Stray(at), args),
            (CommandWord::Word(_) | CommandWord::Need(_) | CommandWord::NeedRest(_), None) => {
                return (met, FormEnd::Short, args)
            }
            (CommandWord::Need(_) | CommandWord::May(_), Some(typed)) => args.push(typed),
            (CommandWord::May(_), None) => continue,
            (CommandWord::Rest(_), _) | (CommandWord::NeedRest(_), Some(_)) => {
                args.extend(&words[at..]);
                at = words.len();
                continue;
            }
        }
        at += 1;
    }
    let end = if at < words.len() {
        FormEnd::Stray(at)
    } else {
        FormEnd::Run
    };
    (met, end, args)
}

/// Resolve a command line against the registered commands.
///
/// The form that meets the MOST fixed words wins, then the one the line got
/// furthest through. So `bind reset` is a reset that still needs its action,
/// not a rebind of an action called `reset`.
pub fn resolve_command(command_line: &str, commands: &[TerminalCommandSpec]) -> ResolvedCommand {
    let words: Vec<&str> = command_line.split_whitespace().collect();
    let Some(&first) = words.first() else {
        return ResolvedCommand::Unknown {
            command: String::new(),
            suggestion: None,
        };
    };
    if let Some(answer) = resolve_sub_verb(&words, commands) {
        return answer;
    }
    let matched: Vec<_> = commands
        .iter()
        .map(|spec| (spec, match_form(spec.form, &words)))
        .filter(|(_, (met, ..))| *met > 0)
        .collect();
    let Some(best) = matched.iter().map(|(_, (met, end, _))| (*met, *end)).max() else {
        return ResolvedCommand::Unknown {
            command: first.to_string(),
            suggestion: nearest_command(first, commands),
        };
    };
    let nearest: Vec<_> = matched
        .into_iter()
        .filter(|(_, (met, end, _))| (*met, *end) == best)
        .collect();
    let (spec, (_, end, args)) = &nearest[0];
    let stray = match end {
        // No two forms both fill one line at the same rank; the catalog is
        // pinned against it by test.
        FormEnd::Run => {
            return ResolvedCommand::Run {
                name: spec.name,
                args: args.iter().map(|word| (*word).to_string()).collect(),
            }
        }
        FormEnd::Short => None,
        FormEnd::Stray(at) => Some(words[*at].to_string()),
    };
    ResolvedCommand::Malformed {
        name: match nearest[..] {
            [_] => spec.name,
            _ => spec.leading_words().next().unwrap_or(spec.name),
        },
        stray,
        forms: nearest.iter().map(|(spec, _)| spec.name).collect(),
    }
}

/// `<command> help` / `<command> version`, the universal sub-verbs. They
/// follow a command's opening fixed words only, so they can never be read out
/// of an argument.
fn resolve_sub_verb(words: &[&str], commands: &[TerminalCommandSpec]) -> Option<ResolvedCommand> {
    let (&verb, opening) = words.split_last()?;
    let (help, version) = (is_help_flag(verb), is_version_flag(verb));
    if opening.is_empty() || !(help || version) {
        return None;
    }
    let opens = |spec: &&TerminalCommandSpec| {
        spec.leading_words()
            .take(opening.len())
            .eq(opening.iter().copied())
    };
    let spec = commands.iter().find(opens)?;
    if help {
        return Some(ResolvedCommand::Usage {
            topic: opening.join(" "),
        });
    }
    // `help version` asks for the `version` command's help.
    (!matches!(
        spec.form.get(opening.len()),
        Some(CommandWord::Rest(_) | CommandWord::NeedRest(_))
    ))
    .then_some(ResolvedCommand::Version)
}

/// The first word of a command that `input` most likely misspells.
fn nearest_command(input: &str, commands: &[TerminalCommandSpec]) -> Option<&'static str> {
    commands
        .iter()
        .filter_map(|spec| spec.leading_words().next())
        .map(|word| (word, levenshtein(input, word)))
        .filter(|(_, distance)| *distance <= 2)
        .min_by_key(|(_, distance)| *distance)
        .map(|(word, _)| word)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let mut previous: Vec<usize> = (0..=b.chars().count()).collect();
    let mut current = vec![0; previous.len()];
    for (i, ca) in a.chars().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.chars().enumerate() {
            let substitution = previous[j] + usize::from(ca != cb);
            let insertion = current[j] + 1;
            let deletion = previous[j + 1] + 1;
            current[j + 1] = substitution.min(insertion).min(deletion);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.chars().count()]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPECS: &[TerminalCommandSpec] = &[
        TerminalCommandSpec {
            name: "help",
            summary: "",
            form: &[
                CommandWord::Word("help"),
                CommandWord::Rest(CommandArg::Free),
            ],
        },
        TerminalCommandSpec {
            name: "purse",
            summary: "",
            form: &[
                CommandWord::Word("purse"),
                CommandWord::May(CommandArg::Free),
            ],
        },
        TerminalCommandSpec {
            name: "purse add",
            summary: "",
            form: &[
                CommandWord::Word("purse"),
                CommandWord::Need(CommandArg::Free),
                CommandWord::Word("add"),
                CommandWord::Need(CommandArg::Free),
            ],
        },
        TerminalCommandSpec {
            name: "purse clear",
            summary: "",
            form: &[
                CommandWord::Word("purse"),
                CommandWord::Word("clear"),
                CommandWord::Need(CommandArg::Free),
            ],
        },
    ];

    fn run(line: &str) -> (&'static str, Vec<String>) {
        match resolve_command(line, SPECS) {
            ResolvedCommand::Run { name, args } => (name, args),
            other => panic!("`{line}` did not run: {other:?}"),
        }
    }

    /// One noun carries several forms, and a line reaches the one whose fixed
    /// words it spells. Only the argument words come out.
    #[test]
    fn a_line_reaches_the_form_whose_words_it_spells() {
        assert_eq!(run("purse"), ("purse", vec![]));
        assert_eq!(run("purse me"), ("purse", vec!["me".to_string()]));
        assert_eq!(
            run("purse me add 5"),
            ("purse add", vec!["me".to_string(), "5".to_string()])
        );
        assert_eq!(
            run("purse clear me"),
            ("purse clear", vec!["me".to_string()])
        );
        assert_eq!(
            run("help purse add"),
            ("help", vec!["purse".to_string(), "add".to_string()])
        );
    }

    /// A line that spells a form's fixed words is that form, short of an
    /// argument. It never falls back to a shorter form that would read the
    /// word as a value.
    #[test]
    fn a_spelled_form_never_falls_back_to_a_shorter_one() {
        for (line, name) in [
            ("purse clear", "purse clear"),
            ("purse me add", "purse add"),
        ] {
            assert_eq!(
                resolve_command(line, SPECS),
                ResolvedCommand::Malformed {
                    name,
                    stray: None,
                    forms: vec![name],
                },
                "{line}"
            );
        }
        assert_eq!(
            resolve_command("purse me take 5", SPECS),
            ResolvedCommand::Malformed {
                name: "purse",
                stray: Some("take".to_string()),
                forms: vec!["purse", "purse add"],
            },
        );
    }

    /// The sub-verbs follow a command's own words, not its arguments.
    #[test]
    fn a_sub_verb_follows_the_command_words_alone() {
        assert_eq!(
            resolve_command("purse --help", SPECS),
            ResolvedCommand::Usage {
                topic: "purse".to_string()
            }
        );
        assert_eq!(resolve_command("purse -v", SPECS), ResolvedCommand::Version);
        assert_eq!(run("help version"), ("help", vec!["version".to_string()]));
        assert_eq!(
            run("purse me add help"),
            ("purse add", vec!["me".to_string(), "help".to_string()])
        );
    }
}

/// `CommandArg`, `CommandWord` and `TerminalCommandSpec`.
pub mod prelude {
    pub use super::{CommandArg, CommandWord, TerminalCommandSpec};
}
