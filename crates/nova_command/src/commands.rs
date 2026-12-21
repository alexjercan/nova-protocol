//! The Command shell's language: the curated catalog, its metadata, the parse
//! entry point both front ends share, and the structured result they both
//! receive.
//!
//! This is NOT the scenario action vocabulary. `EventActionConfig`
//! (`nova_scenario::actions`) stays an authoring and implementation enum; a
//! command exists here because it was deliberately added to
//! [`COMMAND_CATALOG`], and adding a scenario action does not add a command.
//!
//! Everything in this module is pure: it parses a line against the catalog and
//! answers whatever can be answered from the catalog alone (`help`, `commands`,
//! usage, and every parse error). Anything that has to look at the live game is
//! handed back as a [`CommandInvocation`] for the dispatcher above to run, so
//! the CRT and the process channel go through one parser and one result shape.

use std::sync::OnceLock;

use bevy::prelude::Resource;
use nova_input::prelude::{InputBindings, InputSource};

use crate::{
    shell::{resolve_command, CommandArg, CommandWord, ResolvedCommand, TerminalCommandSpec},
    terminal::{CommandInvocation, TerminalRow, TerminalRowKind},
};

/// What a command is allowed to touch. The class is the whole permission model:
/// it decides whether arming is required and whether the run is marked. Its
/// label is the machine-readable word a channel acknowledgement carries; a
/// player reads the [`CommandGroupType`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CommandClass {
    /// Controls the shell itself, abandons one scenario to load another, or
    /// starts or loads a world from the main menu.
    Utility,
    /// Observes state and never mutates it.
    ReadOnly,
    /// Changes the same persisted player settings as the settings UI. Never
    /// marks the run.
    Setting,
    /// Changes the live world. Requires arming, and arming marks the run.
    Cheat,
    /// Does what a pane verb does, through the operation the verb runs: the
    /// same rules, the same change and the same events. Runs only in live
    /// play; never needs arming and never marks the run.
    Action,
}

impl CommandClass {
    /// The lowercase word the channel acknowledges a command with.
    pub fn label(self) -> &'static str {
        match self {
            CommandClass::Utility => "utility",
            CommandClass::ReadOnly => "readonly",
            CommandClass::Setting => "setting",
            CommandClass::Cheat => "cheat",
            CommandClass::Action => "action",
        }
    }

    /// The group `help` and `commands` list this class under.
    pub fn group(self) -> CommandGroupType {
        match self {
            CommandClass::Utility
            | CommandClass::ReadOnly
            | CommandClass::Setting
            | CommandClass::Action => CommandGroupType::Normal,
            CommandClass::Cheat => CommandGroupType::Cheat,
        }
    }
}

/// The two groups a player reads the catalog in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandGroupType {
    /// Runs on any run and never marks it.
    Normal,
    /// Needs `cheats enable`, which marks the run.
    Cheat,
}

impl CommandGroupType {
    /// The groups, in listing order.
    pub const ALL: [CommandGroupType; 2] = [CommandGroupType::Normal, CommandGroupType::Cheat];

    /// The words `commands [normal|cheat]` takes, in [`Self::ALL`] order.
    const WORDS: &'static [&'static str] = &["normal", "cheat"];

    /// The lowercase word `commands` accepts.
    pub fn label(self) -> &'static str {
        match self {
            CommandGroupType::Normal => Self::WORDS[0],
            CommandGroupType::Cheat => Self::WORDS[1],
        }
    }

    /// One line describing what the group may do, for `commands`.
    pub fn summary(self) -> &'static str {
        match self {
            CommandGroupType::Normal => "never marks the run",
            CommandGroupType::Cheat => "needs `cheats enable`, which marks the run",
        }
    }

    /// Parse the word `commands` takes.
    pub fn parse(word: &str) -> Option<Self> {
        CommandGroupType::ALL
            .into_iter()
            .find(|group| group.label().eq_ignore_ascii_case(word))
    }
}

/// The mark a cheat carries in `help`, `commands` and completion.
pub(crate) const CHEAT_TAG: &str = "[CHEAT]";

/// The live-value tokens the catalog names in a [`CommandArg::Live`] argument.
///
/// The token is all this crate knows: it says an argument is a ship without
/// knowing what a ship is. The executor - which does own the world - publishes
/// the values under the same token with
/// [`CommandTerminal::merge_live_values`](crate::terminal::CommandTerminal::merge_live_values),
/// and Tab then completes them.
pub mod live {
    /// Live hull ids, stations included.
    pub const SHIP: &str = "ship";
    /// Live station ids.
    pub const STATION: &str = "station";
    /// Live section ids. A section is addressed by its ship AND its own id, so
    /// the executor publishes them per ship.
    pub const SECTION: &str = "section";
    /// Live docking port ids, published per ship as sections are.
    pub const PORT: &str = "port";
    /// Loaded sector slugs.
    pub const SECTOR: &str = "sector";
    /// Registered scenario ids.
    pub const SCENARIO: &str = "scenario";
    /// The live scenario's variable names.
    pub const VARIABLE: &str = "variable";
    /// Qualified input action names (`flight.mine`).
    pub const ACTION: &str = "action";
    /// The input sources `bind` accepts.
    pub const SOURCE: &str = "source";
    /// Command names, for `help <command>`. Published by the terminal itself
    /// from its own command set, so it needs no executor.
    pub const COMMAND: &str = "command";
    /// The labels the Map pane's live contact list is showing.
    pub const CONTACT: &str = "contact";
    /// The codes of the jobs the player holds (`JOB-2`).
    pub const JOB: &str = "job";
    /// The names of the items the docked trader and the player's hold list.
    pub const GOODS: &str = "goods";
    /// Item ids in the loaded item catalog, mod items included.
    pub const ITEM: &str = "item";
    /// Encounter ids in the loaded encounter catalog, mod encounters
    /// included.
    pub const ENCOUNTER: &str = "encounter";
    /// Node ids in the loaded research tree.
    pub const NODE: &str = "node";
    /// What `research unlock` accepts: a research node ID.
    pub const UNLOCK: &str = "unlock";
    /// Start role ids in the loaded content, for `world new`.
    pub const ROLE: &str = "role";
    /// Worker IDs on the player's station books.
    pub const WORKER: &str = "worker";
    /// A recipe in the loaded production catalog.
    pub const RECIPE: &str = "recipe";
    /// A lost section in the controlled hull's design.
    pub const LOST_SECTION: &str = "lost_section";
    /// A named link point of the selected section.
    pub const SOCKET: &str = "socket";
    /// A prototype from the shipped or modded section catalogue.
    pub const PART: &str = "part";

    /// Every token, so [`noun`] can be pinned against the list by test.
    pub const ALL: &[&str] = &[
        SHIP,
        STATION,
        SECTION,
        SCENARIO,
        VARIABLE,
        ACTION,
        SOURCE,
        COMMAND,
        CONTACT,
        ITEM,
        ENCOUNTER,
        NODE,
        UNLOCK,
        PORT,
        SECTOR,
        JOB,
        GOODS,
        ROLE,
        WORKER,
        RECIPE,
        LOST_SECTION,
        SOCKET,
        PART,
    ];

    /// What the player is being ASKED for, as `help` phrases it. Tab is what
    /// turns the noun into the actual set.
    pub fn noun(token: &str) -> &'static str {
        match token {
            SHIP => {
                "a live hull id, @player for the hull you control or @lock for its travel-lock target"
            }
            STATION => "a live station id",
            SECTION => "a section id on that ship",
            PORT => "a docking port id on that ship",
            SECTOR => "a loaded sector",
            SCENARIO => "a scenario id",
            VARIABLE => "a scenario variable name",
            ACTION => "a qualified input action name",
            SOURCE => "a key, mouse button or pad button",
            COMMAND => "a command name",
            CONTACT => "a contact label on the map",
            JOB => "a held job's code, as the Jobs pane shows it (JOB-2)",
            GOODS => "an item's name, as the Inventory pane lists it",
            ITEM => "an item id",
            ENCOUNTER => "an encounter id",
            NODE => "a research node id",
            UNLOCK => "a research node ID",
            ROLE => "a start role id, as the New Game role list names it",
            WORKER => "an owned station worker id, as `workers` lists it",
            RECIPE => "a recipe id, as `recipes` lists it",
            LOST_SECTION => "a lost design section id on the controlled hull",
            SOCKET => "a named socket on the selected section",
            PART => "a section catalogue prototype id",
            _ => UNNAMED,
        }
    }

    /// The answer [`noun`] gives for a token nobody phrased. Pinned by test.
    pub const UNNAMED: &str = "a value the world knows";
}

/// One command's single source of metadata: what it is called, how it is typed,
/// what it does, what it may touch, and how it is exercised.
///
/// Parsing, completion, `help`, `commands` and the shipped reference all read
/// this one value, so a command cannot be documented in one place and parsed
/// differently in another.
#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    /// The command name: the fixed words of its form (`ammo refill`).
    pub name: &'static str,
    /// The whole typed form, arguments included.
    pub usage: &'static str,
    /// One-line summary for `help` and `commands`.
    pub summary: &'static str,
    /// What the command may touch.
    pub class: CommandClass,
    /// What is typed, position by position. The matcher and Tab read it.
    pub form: &'static [CommandWord],
    /// Worked examples printed by `help <command>`.
    pub examples: &'static [&'static str],
}

impl CommandSpec {
    /// The arguments, in order.
    fn args(&self) -> impl Iterator<Item = CommandArg> {
        self.form.iter().filter_map(|word| word.arg())
    }

    /// This command's listing line, its usage padded to `width`.
    fn listing_row(&self, width: usize) -> TerminalRow {
        let tag = match self.class.group() {
            CommandGroupType::Normal => String::new(),
            CommandGroupType::Cheat => format!("{CHEAT_TAG} "),
        };
        TerminalRow::output(format!("  {:width$}  {tag}{}", self.usage, self.summary))
    }
}

/// The whole Command-shell vocabulary. Deliberately closed: a scenario action
/// becoming a command is an edit HERE, made on purpose.
///
/// One row is one operation. A read and a cheat on the same noun (`credits`,
/// `credits add`) are two rows, so the matcher settles the permission class
/// before the dispatcher sees the line.
pub const COMMAND_CATALOG: &[CommandSpec] = &[
    CommandSpec {
        name: "help",
        usage: "help [command]",
        summary: "Show every command, or explain one",
        class: CommandClass::Utility,
        form: &[
            CommandWord::Word("help"),
            CommandWord::Rest(CommandArg::Live(live::COMMAND)),
        ],
        examples: &["help", "help credits"],
    },
    CommandSpec {
        name: "commands",
        usage: "commands [normal|cheat]",
        summary: "List every command, or one group",
        class: CommandClass::Utility,
        form: &[
            CommandWord::Word("commands"),
            CommandWord::May(CommandArg::Words(CommandGroupType::WORDS)),
        ],
        examples: &["commands", "commands cheat"],
    },
    CommandSpec {
        name: "clear",
        usage: "clear",
        summary: "Restore this shell's introduction",
        class: CommandClass::Utility,
        form: &[CommandWord::Word("clear")],
        examples: &["clear"],
    },
    CommandSpec {
        name: "close",
        usage: "close",
        summary: "Close the terminal and return to what was underneath",
        class: CommandClass::Utility,
        form: &[CommandWord::Word("close")],
        examples: &["close"],
    },
    CommandSpec {
        name: "version",
        usage: "version",
        summary: "Show the game version",
        class: CommandClass::Utility,
        form: &[CommandWord::Word("version")],
        examples: &["version"],
    },
    CommandSpec {
        name: "status",
        usage: "status",
        summary: "Show a compact run and world summary",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("status")],
        examples: &["status"],
    },
    CommandSpec {
        name: "scenario",
        usage: "scenario",
        summary: "Show the current scenario, state and outcome",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("scenario")],
        examples: &["scenario"],
    },
    CommandSpec {
        name: "scenario load",
        usage: "scenario load <id>",
        summary: "Abandon this attempt and load a fresh scenario",
        class: CommandClass::Utility,
        form: &[
            CommandWord::Word("scenario"),
            CommandWord::Word("load"),
            CommandWord::Need(CommandArg::Live(live::SCENARIO)),
        ],
        examples: &["scenario load tutorial"],
    },
    CommandSpec {
        name: "worlds",
        usage: "worlds",
        summary: "List the saved worlds, as the Load list shows them",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("worlds")],
        examples: &["worlds"],
    },
    CommandSpec {
        name: "world new",
        usage: "world new <seed> <role> [name]",
        summary: "Start a New Game from the main menu, as Create does",
        class: CommandClass::Utility,
        form: &[
            CommandWord::Word("world"),
            CommandWord::Word("new"),
            CommandWord::Need(CommandArg::Free),
            CommandWord::Need(CommandArg::Live(live::ROLE)),
            CommandWord::Rest(CommandArg::Free),
        ],
        examples: &[
            "world new 424242 base/industrial",
            "world new 7 base/pirate Red Sky",
        ],
    },
    CommandSpec {
        name: "world load",
        usage: "world load <world>",
        summary: "Load a saved world from the main menu, as Load does",
        class: CommandClass::Utility,
        form: &[
            CommandWord::Word("world"),
            CommandWord::Word("load"),
            CommandWord::NeedRest(CommandArg::Free),
        ],
        examples: &["world load New World"],
    },
    CommandSpec {
        name: "ships",
        usage: "ships",
        summary: "List live hulls, stations included",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("ships")],
        examples: &["ships"],
    },
    CommandSpec {
        name: "ship",
        usage: "ship <ship>",
        summary: "Inspect one hull",
        class: CommandClass::ReadOnly,
        form: &[
            CommandWord::Word("ship"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
        ],
        examples: &["ship @player"],
    },
    CommandSpec {
        name: "stations",
        usage: "stations",
        summary: "List live stations",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("stations")],
        examples: &["stations"],
    },
    CommandSpec {
        name: "station",
        usage: "station <station>",
        summary: "Inspect one station",
        class: CommandClass::ReadOnly,
        form: &[
            CommandWord::Word("station"),
            CommandWord::Need(CommandArg::Live(live::STATION)),
        ],
        examples: &["station @player"],
    },
    CommandSpec {
        name: "sections",
        usage: "sections [ship]",
        summary: "List a hull's sections",
        class: CommandClass::ReadOnly,
        form: &[
            CommandWord::Word("sections"),
            CommandWord::May(CommandArg::Live(live::SHIP)),
        ],
        examples: &["sections", "sections @player"],
    },
    CommandSpec {
        name: "section",
        usage: "section <ship> <section>",
        summary: "Inspect one section of one hull",
        class: CommandClass::ReadOnly,
        form: &[
            CommandWord::Word("section"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Need(CommandArg::Live(live::SECTION)),
        ],
        examples: &["section @player turret_port"],
    },
    CommandSpec {
        name: "inventory",
        usage: "inventory [target]",
        summary: "List a hull's items and load",
        class: CommandClass::ReadOnly,
        form: &[
            CommandWord::Word("inventory"),
            CommandWord::May(CommandArg::Live(live::SHIP)),
        ],
        examples: &["inventory", "inventory @player"],
    },
    CommandSpec {
        name: "credits",
        usage: "credits [target]",
        summary: "Show a hull's credits",
        class: CommandClass::ReadOnly,
        form: &[
            CommandWord::Word("credits"),
            CommandWord::May(CommandArg::Live(live::SHIP)),
        ],
        examples: &["credits", "credits @player"],
    },
    CommandSpec {
        name: "research",
        usage: "research [node]",
        summary: "Show the research tree, or inspect one node",
        class: CommandClass::ReadOnly,
        form: &[
            CommandWord::Word("research"),
            CommandWord::May(CommandArg::Live(live::NODE)),
        ],
        examples: &["research", "research base/pdc_ammo"],
    },
    CommandSpec {
        name: "where",
        usage: "where [target]",
        summary: "Show the sector and position of a hull",
        class: CommandClass::ReadOnly,
        form: &[
            CommandWord::Word("where"),
            CommandWord::May(CommandArg::Live(live::SHIP)),
        ],
        examples: &["where", "where @player"],
    },
    CommandSpec {
        name: "objectives",
        usage: "objectives",
        summary: "List the open objectives",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("objectives")],
        examples: &["objectives"],
    },
    CommandSpec {
        name: "log",
        usage: "log",
        summary: "Print comms, objective updates and ship events",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("log")],
        examples: &["log"],
    },
    CommandSpec {
        name: "variables",
        usage: "variables [name]",
        summary: "List scenario variables, or read one",
        class: CommandClass::ReadOnly,
        form: &[
            CommandWord::Word("variables"),
            CommandWord::May(CommandArg::Live(live::VARIABLE)),
        ],
        examples: &["variables", "variables gates_cleared"],
    },
    CommandSpec {
        name: "bindings",
        usage: "bindings [action]",
        summary: "List input actions, or inspect one",
        class: CommandClass::ReadOnly,
        form: &[
            CommandWord::Word("bindings"),
            CommandWord::May(CommandArg::Live(live::ACTION)),
        ],
        examples: &["bindings", "bindings system.interface_toggle"],
    },
    CommandSpec {
        name: "settings",
        usage: "settings",
        summary: "Show all current settings",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("settings")],
        examples: &["settings"],
    },
    CommandSpec {
        name: "contacts",
        usage: "contacts",
        summary: "List Local map contact codes and ranges",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("contacts")],
        examples: &["contacts"],
    },
    CommandSpec {
        name: "lock",
        usage: "lock <contact>",
        summary: "Set the travel lock on a contact in sensor sight",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("lock"),
            CommandWord::Need(CommandArg::Live(live::CONTACT)),
        ],
        examples: &["lock AST-1"],
    },
    CommandSpec {
        name: "goto",
        usage: "goto",
        summary: "Fly to the current travel lock with ordinary GOTO",
        class: CommandClass::Action,
        form: &[CommandWord::Word("goto")],
        examples: &["goto"],
    },
    CommandSpec {
        name: "stop",
        usage: "stop",
        summary: "Brake the controlled hull with ordinary STOP",
        class: CommandClass::Action,
        form: &[CommandWord::Word("stop")],
        examples: &["stop"],
    },
    CommandSpec {
        name: "flight dock",
        usage: "flight dock",
        summary: "Capture a dock with the locked hull at the current pose",
        class: CommandClass::Action,
        form: &[CommandWord::Word("flight"), CommandWord::Word("dock")],
        examples: &["flight dock"],
    },
    CommandSpec {
        name: "flight undock",
        usage: "flight undock",
        summary: "Release the controlled hull's dock",
        class: CommandClass::Action,
        form: &[CommandWord::Word("flight"), CommandWord::Word("undock")],
        examples: &["flight undock"],
    },
    CommandSpec {
        name: "fleet hold",
        usage: "fleet <ship> hold",
        summary: "Order a fleet escort to brake and hold position",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("fleet"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("hold"),
        ],
        examples: &["fleet escort_1 hold"],
    },
    CommandSpec {
        name: "fleet follow",
        usage: "fleet <ship> follow",
        summary: "Order a fleet escort back into formation",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("fleet"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("follow"),
        ],
        examples: &["fleet escort_1 follow"],
    },
    CommandSpec {
        name: "recipes",
        usage: "recipes",
        summary: "List recipes at the controlled hull's Craft site",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("recipes")],
        examples: &["recipes"],
    },
    CommandSpec {
        name: "craft",
        usage: "craft <recipe> [batches]",
        summary: "Pay the live Craft plan and queue its work",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("craft"),
            CommandWord::Need(CommandArg::Live(live::RECIPE)),
            CommandWord::May(CommandArg::Free),
        ],
        examples: &["craft base/hull_plate", "craft base/pdc_round 2"],
    },
    CommandSpec {
        name: "research start",
        usage: "research start <node>",
        summary: "Queue a research node with its unmet prerequisites",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("research"),
            CommandWord::Word("start"),
            CommandWord::Need(CommandArg::Live(live::NODE)),
        ],
        examples: &["research start base/hull_repair"],
    },
    CommandSpec {
        name: "research cancel",
        usage: "research cancel <node>",
        summary: "Cancel a node and its queued dependents, keeping completed units",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("research"),
            CommandWord::Word("cancel"),
            CommandWord::Need(CommandArg::Live(live::NODE)),
        ],
        examples: &["research cancel base/hull_repair"],
    },
    CommandSpec {
        name: "research move",
        usage: "research move <node> <first|up|down>",
        summary: "Move a queued node without breaking prerequisite order",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("research"),
            CommandWord::Word("move"),
            CommandWord::Need(CommandArg::Live(live::NODE)),
            CommandWord::Need(CommandArg::Words(&["first", "up", "down"])),
        ],
        examples: &["research move base/hull_repair first"],
    },
    CommandSpec {
        name: "workers",
        usage: "workers",
        summary: "List workers on owned station books",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("workers")],
        examples: &["workers"],
    },
    CommandSpec {
        name: "worker",
        usage: "worker <id> <idle|mine|trade|patrol|release>",
        summary: "Give an owned station worker a job or release it to the fleet",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("worker"),
            CommandWord::Need(CommandArg::Live(live::WORKER)),
            CommandWord::Need(CommandArg::Words(&[
                "idle", "mine", "trade", "patrol", "release",
            ])),
        ],
        examples: &["worker sector_0_1_n6_owned_hull_0 idle"],
    },
    CommandSpec {
        name: "worker assign",
        usage: "worker <ship> assign <station>",
        summary: "Assign an owned fleet ship to an owned station on Idle",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("worker"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("assign"),
            CommandWord::Need(CommandArg::Live(live::STATION)),
        ],
        examples: &["worker sector_0_1_n6_owned_hull_0 assign sector_0_1_n6_station_0"],
    },
    CommandSpec {
        name: "worker move",
        usage: "worker <id> move <station>",
        summary: "Move a worker to another owned station",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("worker"),
            CommandWord::Need(CommandArg::Live(live::WORKER)),
            CommandWord::Word("move"),
            CommandWord::Need(CommandArg::Live(live::STATION)),
        ],
        examples: &["worker sector_0_1_n6_owned_hull_0 move sector_0_1_n6_station_0"],
    },
    CommandSpec {
        name: "jobs",
        usage: "jobs",
        summary: "List the job offers and held jobs, as the Jobs pane does",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("jobs")],
        examples: &["jobs"],
    },
    CommandSpec {
        name: "job accept",
        usage: "job accept <offer>",
        summary: "Accept an offer by the number `jobs` lists it under",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("job"),
            CommandWord::Word("accept"),
            CommandWord::Need(CommandArg::Free),
        ],
        examples: &["job accept 1"],
    },
    CommandSpec {
        name: "job hand-in",
        usage: "job hand-in <job>",
        summary: "Hand a held job in at the docked station",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("job"),
            CommandWord::Word("hand-in"),
            CommandWord::Need(CommandArg::Live(live::JOB)),
        ],
        examples: &["job hand-in JOB-1"],
    },
    CommandSpec {
        name: "job drop",
        usage: "job drop <job>",
        summary: "Drop a held job, with no payout",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("job"),
            CommandWord::Word("drop"),
            CommandWord::Need(CommandArg::Live(live::JOB)),
        ],
        examples: &["job drop JOB-1"],
    },
    CommandSpec {
        name: "job refresh",
        usage: "job refresh <offer>",
        summary: "Pay the station's fee to swap a board offer for a fresh one",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("job"),
            CommandWord::Word("refresh"),
            CommandWord::Need(CommandArg::Free),
        ],
        examples: &["job refresh 2"],
    },
    CommandSpec {
        name: "job decline",
        usage: "job decline <offer>",
        summary: "Decline the standing hail offer, for no fee",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("job"),
            CommandWord::Word("decline"),
            CommandWord::Need(CommandArg::Free),
        ],
        examples: &["job decline 1"],
    },
    CommandSpec {
        name: "market",
        usage: "market",
        summary: "List the docked trader's prices and your hold's",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("market")],
        examples: &["market"],
    },
    CommandSpec {
        name: "buy",
        usage: "buy <count> <item>",
        summary: "Buy items from the docked trader at its price now",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("buy"),
            CommandWord::Need(CommandArg::Free),
            CommandWord::NeedRest(CommandArg::Live(live::GOODS)),
        ],
        examples: &["buy 2 Hull plate"],
    },
    CommandSpec {
        name: "sell",
        usage: "sell <count> <item>",
        summary: "Sell items from your hold to the docked trader at its price now",
        class: CommandClass::Action,
        form: &[
            CommandWord::Word("sell"),
            CommandWord::Need(CommandArg::Free),
            CommandWord::NeedRest(CommandArg::Live(live::GOODS)),
        ],
        examples: &["sell 4 Iron ore"],
    },
    CommandSpec {
        name: "graphics",
        usage: "graphics [preset]",
        summary: "Print or change the graphics quality preset",
        class: CommandClass::Setting,
        form: &[
            CommandWord::Word("graphics"),
            CommandWord::May(CommandArg::Words(&["low", "medium", "high"])),
        ],
        examples: &["graphics", "graphics low"],
    },
    CommandSpec {
        name: "volume",
        usage: "volume [channel [value]]",
        summary: "Print or change a mixer channel's volume",
        class: CommandClass::Setting,
        form: &[
            CommandWord::Word("volume"),
            CommandWord::May(CommandArg::Words(&[
                "master",
                "effects",
                "interface",
                "music",
            ])),
            CommandWord::May(CommandArg::Free),
        ],
        examples: &[
            "volume",
            "volume master",
            "volume effects 0.4",
            "volume music 0",
        ],
    },
    CommandSpec {
        name: "window",
        usage: "window [mode]",
        summary: "Print or change the window mode",
        class: CommandClass::Setting,
        form: &[
            CommandWord::Word("window"),
            CommandWord::May(CommandArg::Words(&["windowed", "borderless"])),
        ],
        examples: &["window", "window borderless"],
    },
    CommandSpec {
        name: "bind",
        usage: "bind <action> <input>",
        summary: "Rebind one input action",
        class: CommandClass::Setting,
        form: &[
            CommandWord::Word("bind"),
            CommandWord::Need(CommandArg::Live(live::ACTION)),
            CommandWord::Need(CommandArg::Live(live::SOURCE)),
        ],
        examples: &["bind system.interface_toggle F1"],
    },
    CommandSpec {
        name: "bind reset",
        usage: "bind reset <action>",
        summary: "Restore one action's registered default",
        class: CommandClass::Setting,
        form: &[
            CommandWord::Word("bind"),
            CommandWord::Word("reset"),
            CommandWord::Need(CommandArg::Live(live::ACTION)),
        ],
        examples: &["bind reset system.interface_toggle"],
    },
    CommandSpec {
        name: "encounters",
        usage: "encounters",
        summary: "List the loaded encounters and the live one",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("encounters")],
        examples: &["encounters"],
    },
    CommandSpec {
        name: "cheats status",
        usage: "cheats status",
        summary: "Report arming and run-mark state",
        class: CommandClass::ReadOnly,
        form: &[CommandWord::Word("cheats"), CommandWord::Word("status")],
        examples: &["cheats status"],
    },
    CommandSpec {
        name: "cheats enable",
        usage: "cheats enable",
        summary: "Arm cheats and mark this run, one way",
        class: CommandClass::Cheat,
        form: &[CommandWord::Word("cheats"), CommandWord::Word("enable")],
        examples: &["cheats enable"],
    },
    CommandSpec {
        name: "give",
        usage: "give <target> <item> [count]",
        summary: "Add items to a hull's hold",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("give"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Need(CommandArg::Live(live::ITEM)),
            CommandWord::May(CommandArg::Free),
        ],
        examples: &[
            "give @player base/HullPlate",
            "give @player base/HullPlate 12",
        ],
    },
    CommandSpec {
        name: "take",
        usage: "take <target> <item> [count]",
        summary: "Remove items from a hull's hold",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("take"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Need(CommandArg::Live(live::ITEM)),
            CommandWord::May(CommandArg::Free),
        ],
        examples: &["take @player base/HullPlate 12"],
    },
    CommandSpec {
        name: "credits add",
        usage: "credits <target> add <amount>",
        summary: "Add a signed amount to a hull's credits",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("credits"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("add"),
            CommandWord::Need(CommandArg::Free),
        ],
        examples: &["credits @player add 5000", "credits @player add -500"],
    },
    CommandSpec {
        name: "credits set",
        usage: "credits <target> set <amount>",
        summary: "Set a hull's credits",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("credits"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("set"),
            CommandWord::Need(CommandArg::Free),
        ],
        examples: &["credits @player set 0"],
    },
    CommandSpec {
        name: "ammo refill",
        usage: "ammo <ship> refill [section]",
        summary: "Refill every finite magazine, or one",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("ammo"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("refill"),
            CommandWord::May(CommandArg::Live(live::SECTION)),
        ],
        examples: &["ammo @player refill", "ammo @player refill turret_port"],
    },
    CommandSpec {
        name: "ammo infinite",
        usage: "ammo <ship> infinite <on|off>",
        summary: "Turn unlimited ammunition on or off",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("ammo"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("infinite"),
            CommandWord::Need(CommandArg::Words(&["on", "off"])),
        ],
        examples: &["ammo @player infinite on", "ammo @player infinite off"],
    },
    CommandSpec {
        name: "rcs refill",
        usage: "rcs <target> refill",
        summary: "Refill a hull's RCS budget",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("rcs"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("refill"),
        ],
        examples: &["rcs @player refill"],
    },
    CommandSpec {
        name: "repair",
        usage: "repair <target> [section]",
        summary: "Restore a hull's surviving sections, or one",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("repair"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::May(CommandArg::Live(live::SECTION)),
        ],
        examples: &["repair @player", "repair @lock turret_port"],
    },
    CommandSpec {
        name: "research unlock",
        usage: "research unlock <node>",
        summary: "Finish one level of a node and its missing prerequisites",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("research"),
            CommandWord::Word("unlock"),
            CommandWord::Need(CommandArg::Live(live::UNLOCK)),
        ],
        examples: &[
            "research unlock base/pdc_ammo",
            "research unlock base/t2_metallurgy",
        ],
    },
    CommandSpec {
        name: "section rebuild",
        usage: "section <ship> rebuild <lost-section>",
        summary: "Pay the ordinary Rebuild cost for a lost section on the controlled hull",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("section"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("rebuild"),
            CommandWord::Need(CommandArg::Live(live::LOST_SECTION)),
        ],
        examples: &["section @player rebuild drive_dorsal"],
    },
    CommandSpec {
        name: "section add",
        usage: "section <ship> add <section> <socket> <part>",
        summary: "Pay for ordinary Refit placement at a named socket on the controlled hull",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("section"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("add"),
            CommandWord::Need(CommandArg::Live(live::SECTION)),
            CommandWord::Need(CommandArg::Live(live::SOCKET)),
            CommandWord::Need(CommandArg::Live(live::PART)),
        ],
        examples: &["section @player add plate_0 positive_x base/light_hull_section"],
    },
    CommandSpec {
        name: "section damage",
        usage: "section <ship> damage <section> <hp>",
        summary: "Apply normal integrity damage to a live section",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("section"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("damage"),
            CommandWord::Need(CommandArg::Live(live::SECTION)),
            CommandWord::Need(CommandArg::Free),
        ],
        examples: &["section @player damage bridge 100"],
    },
    CommandSpec {
        name: "ship destroy",
        usage: "ship <ship> destroy",
        summary: "Start ordinary structural collapse on a non-controlled ship",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("ship"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("destroy"),
        ],
        examples: &["ship patrol_picket destroy"],
    },
    CommandSpec {
        name: "encounter start",
        usage: "encounter start <id>",
        summary: "Fire one encounter ahead of the player ship",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("encounter"),
            CommandWord::Word("start"),
            CommandWord::Need(CommandArg::Live(live::ENCOUNTER)),
        ],
        examples: &["encounter start base/distress_call"],
    },
    CommandSpec {
        name: "teleport near",
        usage: "teleport <ship> near <target>",
        summary: "Put a ship beside another hull",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("teleport"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("near"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
        ],
        examples: &["teleport @player near patrol_picket"],
    },
    CommandSpec {
        name: "teleport to",
        usage: "teleport <ship> to <sector> <x> <y> <z>",
        summary: "Put a ship meters off a sector's centre",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("teleport"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Word("to"),
            CommandWord::Need(CommandArg::Live(live::SECTOR)),
            CommandWord::Need(CommandArg::Free),
            CommandWord::Need(CommandArg::Free),
            CommandWord::Need(CommandArg::Free),
        ],
        examples: &["teleport @player to sector_1_0_n2 0 -500 12000"],
    },
    CommandSpec {
        name: "dock",
        usage: "dock <ship> <target> [port]",
        summary: "Dock a ship at a hull's free port",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("dock"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
            CommandWord::May(CommandArg::Live(live::PORT)),
        ],
        examples: &[
            "dock @player patrol_picket",
            "dock @player patrol_picket dock_aft",
        ],
    },
    CommandSpec {
        name: "undock",
        usage: "undock <ship>",
        summary: "Let a docked ship go",
        class: CommandClass::Cheat,
        form: &[
            CommandWord::Word("undock"),
            CommandWord::Need(CommandArg::Live(live::SHIP)),
        ],
        examples: &["undock @player"],
    },
];

/// The catalog as the shared matcher sees it - one [`TerminalCommandSpec`] per
/// catalog row, every one dispatching to the command layer. Built once and
/// lent out: every caller reads the same slice, none copies it.
pub fn command_shell_specs() -> &'static [TerminalCommandSpec] {
    static SPECS: OnceLock<Vec<TerminalCommandSpec>> = OnceLock::new();
    SPECS.get_or_init(|| {
        COMMAND_CATALOG
            .iter()
            .map(|spec| TerminalCommandSpec {
                name: spec.name,
                summary: spec.summary,
                form: spec.form,
            })
            .collect()
    })
}

/// How many commands the catalog holds - the number the shell's introduction
/// reports. Computed, never written down twice.
pub fn command_registry_count() -> usize {
    COMMAND_CATALOG.len()
}

/// One catalog row by name.
pub fn command_spec(name: &str) -> Option<&'static CommandSpec> {
    COMMAND_CATALOG.iter().find(|spec| spec.name == name)
}

/// The Command-shell footer hints that name a FIXED key: the shell's own
/// editing keys, which are part of the terminal's grammar rather than player
/// bindings. Escape means BACK: it closes the modal onto the surface it was
/// opened over.
pub const COMMAND_SHELL_HINTS: &[&str] = &[
    "ENTER: RUN",
    "UP/DN: HISTORY",
    "PGUP/PGDN: SCROLL",
    "ESC: BACK",
    "TYPE HELP",
];

/// The Command-shell footer, with the rebindable completion key resolved
/// against the live table.
///
/// The interface key doubles as autocomplete while the modal has the screen,
/// so a player who moved `interface_toggle` moved this too.
pub fn command_shell_hints(bindings: &InputBindings) -> Vec<String> {
    let completion = bindings
        .get("interface_toggle")
        .and_then(|action| action.keyboard.first())
        .map(InputSource::readout_label)
        .unwrap_or_else(|| "Tab".to_string())
        .to_uppercase();
    let mut hints = vec![format!("{completion}: COMPLETE")];
    hints.extend(COMMAND_SHELL_HINTS.iter().map(|hint| (*hint).to_string()));
    hints
}

/// How a command ended, for both the shell's colouring and the channel's ack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandStatus {
    /// The command ran and did what it says.
    Ok,
    /// The command exists and was understood, but is not permitted right now
    /// (an unarmed cheat, a surface that has no such state).
    Refused,
    /// The input was wrong: an unknown command, bad arguments, an id that does
    /// not resolve.
    Error,
}

impl CommandStatus {
    /// The lowercase word the channel ack carries.
    pub fn label(self) -> &'static str {
        match self {
            CommandStatus::Ok => "ok",
            CommandStatus::Refused => "refused",
            CommandStatus::Error => "error",
        }
    }
}

/// What running one command produced. The CRT prints [`Self::rows`]; the channel
/// acks [`Self::command`], [`Self::class`] and [`Self::status`] with
/// [`Self::detail`] as the one-line answer. Both front ends receive exactly
/// this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandResult {
    /// The resolved command name, or the offending word when nothing resolved.
    pub command: String,
    /// The class of the resolved command; `None` when nothing resolved.
    pub class: Option<CommandClass>,
    /// How it ended.
    pub status: CommandStatus,
    /// The rows a shell prints.
    pub rows: Vec<TerminalRow>,
    /// One line summarising the outcome, for a caller with no screen.
    pub detail: String,
}

impl CommandResult {
    /// A successful result whose rows are `rows` and whose ack line is `detail`.
    pub fn ok(name: impl Into<String>, class: CommandClass, detail: impl Into<String>) -> Self {
        Self {
            command: name.into(),
            class: Some(class),
            status: CommandStatus::Ok,
            rows: Vec::new(),
            detail: detail.into(),
        }
    }

    /// A refusal: understood, not permitted. The detail is printed as a warning
    /// row so a player is told why.
    pub fn refused(
        name: impl Into<String>,
        class: CommandClass,
        detail: impl Into<String>,
    ) -> Self {
        let detail = detail.into();
        Self {
            command: name.into(),
            class: Some(class),
            status: CommandStatus::Refused,
            rows: vec![TerminalRow::warn(detail.clone())],
            detail,
        }
    }

    /// A failure: bad input. The detail is printed as an error row.
    pub fn error(
        name: impl Into<String>,
        class: Option<CommandClass>,
        detail: impl Into<String>,
    ) -> Self {
        let detail = detail.into();
        Self {
            command: name.into(),
            class,
            status: CommandStatus::Error,
            rows: vec![TerminalRow::error(detail.clone())],
            detail,
        }
    }

    /// Replace the rows, keeping the status and ack line.
    #[must_use]
    pub fn with_rows(mut self, rows: Vec<TerminalRow>) -> Self {
        self.rows = rows;
        self
    }

    /// Append rows.
    #[must_use]
    pub fn and_rows(mut self, rows: impl IntoIterator<Item = TerminalRow>) -> Self {
        self.rows.extend(rows);
        self
    }
}

/// What a parsed command line turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandOutcome {
    /// Answered from the catalog alone - help, a listing, or a parse error. No
    /// world was needed and none will be touched.
    Answer(Box<CommandResult>),
    /// A real command: hand it to the dispatcher, which runs it against the
    /// live game.
    Invoke(CommandInvocation),
}

/// A command line that did not resolve.
///
/// The [`ResolvedCommand`] error arms are one vocabulary: a typo reads the same
/// after Enter at `cmd>`, in a process-channel ack, and under the caret while
/// it is still being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError {
    /// The command the error is about, or the offending word when nothing
    /// matched. Not necessarily a registered name: `ammo` is a word the
    /// catalog spells only inside longer names.
    pub command: String,
    /// The `command: reason` sentence the error row carries, and the one-line
    /// answer a caller with no screen acks.
    pub headline: String,
    /// What the live prompt shows under the caret while the line is still being
    /// typed. `None` when the error has nothing short worth saying: an unknown
    /// word with no near match would only repeat what the red prompt shows.
    pub hint: Option<String>,
    body: CommandErrorBody,
}

/// What a [`CommandError`] prints UNDER its headline.
#[derive(Debug, Clone, PartialEq, Eq)]
enum CommandErrorBody {
    /// The usage of the nearest commands: one prints its whole help block,
    /// several print a line each.
    Usage(Vec<&'static str>),
    /// The optional did-you-mean, then a pointer back at `help` - a real shell
    /// points at its usage rather than dead-ending on the not-found line.
    NotFound,
}

impl CommandError {
    /// Classify a resolved command line, or `None` when it RESOLVED: `Run`,
    /// `Usage` and `Version` are not errors and the caller answers those
    /// itself.
    pub fn from_resolved(resolved: &ResolvedCommand) -> Option<Self> {
        match resolved {
            ResolvedCommand::Run { .. }
            | ResolvedCommand::Usage { .. }
            | ResolvedCommand::Version => None,
            ResolvedCommand::Malformed { name, stray, forms } => {
                let headline = match stray {
                    Some(word) => format!("{name}: unexpected '{word}'"),
                    None => format!("{name}: incomplete command"),
                };
                Some(Self {
                    command: (*name).to_string(),
                    hint: Some(headline.clone()),
                    headline,
                    body: CommandErrorBody::Usage(forms.clone()),
                })
            }
            ResolvedCommand::Unknown {
                command,
                suggestion,
            } => Some(Self {
                command: command.clone(),
                headline: format!("command not found: {command}"),
                // The near match is the half worth repeating under the caret;
                // the not-found line only restates the red prompt.
                hint: suggestion.map(|suggestion| format!("did you mean {suggestion}?")),
                body: CommandErrorBody::NotFound,
            }),
        }
    }

    /// The scrollback rows this error prints: the headline, then the body.
    pub fn rows(&self) -> Vec<TerminalRow> {
        let mut rows = vec![TerminalRow::error(self.headline.clone())];
        match &self.body {
            CommandErrorBody::Usage(names) => match names[..] {
                [name] => rows.extend(usage_rows(name)),
                _ => {
                    let specs: Vec<_> =
                        names.iter().filter_map(|name| command_spec(name)).collect();
                    rows.push(TerminalRow::output("Usage:"));
                    rows.extend(listing_rows(&specs));
                }
            },
            CommandErrorBody::NotFound => {
                rows.extend(self.hint.clone().map(TerminalRow::warn));
                rows.push(TerminalRow::dim("Type 'help' for a list of commands."));
            }
        }
        rows
    }
}

/// `specs` as one aligned listing.
fn listing_rows(specs: &[&CommandSpec]) -> Vec<TerminalRow> {
    let width = specs.iter().map(|spec| spec.usage.len()).max().unwrap_or(0);
    specs.iter().map(|spec| spec.listing_row(width)).collect()
}

/// Parse one command line against `specs` (the Command catalog as the matcher
/// sees it). This is the ONE entry point both the CRT prompt and the process
/// channel use, so the two cannot drift.
pub fn resolve_command_line(line: &str, specs: &[TerminalCommandSpec]) -> CommandOutcome {
    let line = line.trim();
    if line.is_empty() {
        return CommandOutcome::Answer(Box::new(CommandResult::error(
            "",
            None,
            "empty command line",
        )));
    }
    match resolve_command(line, specs) {
        ResolvedCommand::Run { name, args } => {
            let Some(spec) = command_spec(name) else {
                return CommandOutcome::Answer(Box::new(CommandResult::error(
                    name,
                    None,
                    format!("{name}: no catalog entry"),
                )));
            };
            // These are answers about the catalog and the build, so they are
            // served here rather than costing the dispatcher a round trip.
            match name {
                "help" => CommandOutcome::Answer(Box::new(help_result(&args))),
                "commands" => CommandOutcome::Answer(Box::new(commands_result(args.first()))),
                "version" => CommandOutcome::Answer(Box::new(version_result())),
                _ => CommandOutcome::Invoke(CommandInvocation {
                    name: spec.name,
                    class: spec.class,
                    args,
                }),
            }
        }
        ResolvedCommand::Usage { topic } => CommandOutcome::Answer(Box::new(usage_result(&topic))),
        ResolvedCommand::Version => CommandOutcome::Answer(Box::new(version_result())),
        error @ (ResolvedCommand::Malformed { .. } | ResolvedCommand::Unknown { .. }) => {
            let error = CommandError::from_resolved(&error)
                .expect("the matched arms are exactly the ones that do not resolve");
            CommandOutcome::Answer(Box::new(CommandResult {
                class: command_spec(&error.command).map(|spec| spec.class),
                status: CommandStatus::Error,
                rows: error.rows(),
                detail: error.headline,
                command: error.command,
            }))
        }
    }
}

fn version_line() -> String {
    format!("NOVA OS v{} // COMMANDS", nova_info::APP_VERSION)
}

fn version_result() -> CommandResult {
    CommandResult::ok("version", CommandClass::Utility, version_line())
        .with_rows(vec![TerminalRow::info(version_line())])
}

/// The `help` answer: the whole catalog, or one command's block.
///
/// Bare `help` LISTS. A shell whose help only says "type a command" teaches
/// nothing, and the catalog is the one thing a player arriving at `cmd>` does
/// not have: every command, the cheats apart from the rest, with the keys that
/// drive the prompt under it.
fn help_result(args: &[String]) -> CommandResult {
    // A command name can be several words, so the arguments are the NAME, not
    // a name and its own arguments.
    let command = args.join(" ");
    if command.is_empty() {
        let mut rows = vec![
            TerminalRow::info(format!(
                "{} commands in {} groups. Usage: <command> [arguments]",
                command_registry_count(),
                CommandGroupType::ALL.len(),
            )),
            TerminalRow::dim(String::new()),
        ];
        rows.extend(command_list_rows(None));
        rows.extend(shell_key_rows());
        return CommandResult::ok(
            "help",
            CommandClass::Utility,
            format!("listed {} commands", command_registry_count()),
        )
        .with_rows(rows);
    }
    usage_result(&command)
}

/// What drives the prompt itself, printed under every catalog listing. These
/// are the emulator's keys, not commands, so they have no catalog row to be
/// read off - and a player who cannot find them types blind.
fn shell_key_rows() -> Vec<TerminalRow> {
    vec![
        TerminalRow::dim(String::new()),
        TerminalRow::info("PROMPT"),
        TerminalRow::output("  Tab            complete a command, or the argument under the caret"),
        TerminalRow::output("  Up / Down      walk this shell's history"),
        TerminalRow::output("  Ctrl+A / E     caret to the start / end of the line"),
        TerminalRow::output("  Ctrl+U / K     cut to the start / end of the line"),
        TerminalRow::output("  Esc            close the terminal and return to what was under it"),
        TerminalRow::dim("Type 'help <command>' for one command's details."),
        TerminalRow::dim(
            "Cheats are refused until `cheats enable` arms them, and arming marks the run.",
        ),
    ]
}

/// `help <topic>` / `<topic> help`: the full block of every command the topic
/// opens. `credits` covers the read and both cheats on it.
fn usage_result(topic: &str) -> CommandResult {
    let specs = topic_specs(topic);
    if specs.is_empty() {
        return CommandResult::error(topic, None, format!("no help for '{topic}'"));
    }
    let detail = specs.iter().map(|spec| spec.usage).collect::<Vec<_>>();
    CommandResult {
        command: topic.to_string(),
        class: command_spec(topic).map(|spec| spec.class),
        status: CommandStatus::Ok,
        rows: usage_rows(topic),
        detail: detail.join("; "),
    }
}

/// Every command whose name is `topic` or opens with it, in catalog order.
fn topic_specs(topic: &str) -> Vec<&'static CommandSpec> {
    COMMAND_CATALOG
        .iter()
        .filter(|spec| {
            spec.name
                .strip_prefix(topic)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
        .collect()
}

/// One topic's help: a block per command it opens, a blank row between them.
pub fn usage_rows(topic: &str) -> Vec<TerminalRow> {
    let specs = topic_specs(topic);
    if specs.is_empty() {
        return vec![TerminalRow::error(format!("no help for '{topic}'"))];
    }
    let mut rows = Vec::new();
    for spec in specs {
        if !rows.is_empty() {
            rows.push(TerminalRow::dim(String::new()));
        }
        rows.extend(command_block(spec));
    }
    rows
}

/// One command's help block: title, usage, arguments and examples.
fn command_block(spec: &CommandSpec) -> Vec<TerminalRow> {
    let tag = match spec.class.group() {
        CommandGroupType::Normal => String::new(),
        CommandGroupType::Cheat => format!(" {CHEAT_TAG}"),
    };
    let mut rows = vec![
        TerminalRow::info(format!("{}{tag} - {}", spec.name, spec.summary)),
        TerminalRow::output(format!("Usage: {}", spec.usage)),
    ];
    if spec.args().next().is_some() {
        rows.push(TerminalRow::output("Arguments:"));
    }
    rows.extend(
        spec.form
            .iter()
            .filter_map(|word| argument_line(*word))
            .enumerate()
            .map(|(at, line)| TerminalRow::dim(format!("  {}. {line}", at + 1))),
    );
    rows.push(TerminalRow::output("Examples:"));
    rows.extend(
        spec.examples
            .iter()
            .map(|example| TerminalRow::dim(format!("  {example}"))),
    );
    if spec.class == CommandClass::Cheat && spec.name != "cheats enable" {
        rows.push(TerminalRow::warn(
            "Refused until `cheats enable` arms cheats; arming marks the run.",
        ));
    }
    rows
}

/// What one position accepts, as `help <command>` says it, or `None` at a
/// fixed word. A live token is printed as the noun it names, because that is
/// what a player is being asked for; Tab is what turns the noun into the
/// actual set.
fn argument_line(word: CommandWord) -> Option<String> {
    let accepts = match word.arg()? {
        CommandArg::Words(words) => format!("one of {}", words.join(", ")),
        CommandArg::Live(token) => format!("{} (Tab lists it)", live::noun(token)),
        CommandArg::Free => "a value".to_string(),
    };
    Some(match word {
        CommandWord::May(_) | CommandWord::Rest(_) => format!("optional: {accepts}"),
        CommandWord::Word(_) | CommandWord::Need(_) | CommandWord::NeedRest(_) => accepts,
    })
}

/// `commands [normal|cheat]`: the catalog, aligned, whole or filtered.
fn commands_result(group: Option<&String>) -> CommandResult {
    let filter = match group.map(|word| (word, CommandGroupType::parse(word))) {
        None => None,
        Some((_, Some(group))) => Some(group),
        Some((word, None)) => {
            return CommandResult::error(
                "commands",
                Some(CommandClass::Utility),
                format!(
                    "commands: no group named '{word}' ({})",
                    CommandGroupType::WORDS.join(", ")
                ),
            )
        }
    };
    CommandResult::ok(
        "commands",
        CommandClass::Utility,
        match filter {
            Some(group) => format!("listed the {} commands", group.label()),
            None => format!("listed {} commands", command_registry_count()),
        },
    )
    .with_rows(command_list_rows(filter))
    .and_rows([TerminalRow::dim("Type 'help <command>' for details.")])
}

/// The catalog listing, in [`CommandGroupType::ALL`] order.
pub fn command_list_rows(filter: Option<CommandGroupType>) -> Vec<TerminalRow> {
    let mut rows = Vec::new();
    for group in CommandGroupType::ALL {
        if filter.is_some_and(|wanted| wanted != group) {
            continue;
        }
        if !rows.is_empty() {
            rows.push(TerminalRow::dim(String::new()));
        }
        rows.push(TerminalRow::info(format!(
            "{} - {}",
            group.label().to_uppercase(),
            group.summary()
        )));
        let specs: Vec<_> = COMMAND_CATALOG
            .iter()
            .filter(|spec| spec.class.group() == group)
            .collect();
        rows.extend(listing_rows(&specs));
    }
    rows
}

/// The Command shell's staged introduction, revealed row-by-row on first entry
/// and reprinted whole by `clear`.
///
/// `world` describes the live context (`tutorial / paused`, `main menu /
/// idle`, `ship editor / paused`, `no scenario / idle`); `armed` is whether the
/// player has run `cheats enable` in this run.
pub fn command_intro_rows(world: &str, armed: bool) -> Vec<TerminalRow> {
    let cheats = if armed {
        "enabled / run marked"
    } else {
        "disabled / run clean"
    };
    vec![
        TerminalRow::info(version_line()),
        TerminalRow::dim("POST ......... command shell / ok"),
        TerminalRow::dim("CORE ......... local game runtime / attached"),
        TerminalRow::dim(format!(
            "REGISTRY ..... {} commands / ready",
            command_registry_count()
        )),
        TerminalRow::dim(format!("WORLD ........ {world}")),
        TerminalRow::new(
            if armed {
                TerminalRowKind::Warn
            } else {
                TerminalRowKind::Dim
            },
            format!("CHEATS ....... {cheats}"),
        ),
        TerminalRow::warn("Hint: type `help` and press Enter."),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every catalog example has to be a line the parser accepts, or the help
    /// text teaches something that does not work. `help ammo infinite` was
    /// exactly that: a two-word name arriving as two arguments.
    #[test]
    fn every_documented_example_parses() {
        let specs = command_shell_specs();
        for spec in COMMAND_CATALOG {
            for example in spec.examples {
                let outcome = resolve_command_line(example, specs);
                let bad = match &outcome {
                    CommandOutcome::Answer(result) => result.status == CommandStatus::Error,
                    CommandOutcome::Invoke(_) => false,
                };
                assert!(!bad, "`{example}` (from {}) does not parse", spec.name);
            }
        }
    }

    /// The usage a player reads and the form the matcher walks are two
    /// spellings of one command: the same words in the same places, and the
    /// name is the fixed ones.
    #[test]
    fn every_usage_spells_its_own_form() {
        for spec in COMMAND_CATALOG {
            let words: Vec<&str> = spec.form.iter().filter_map(|word| word.literal()).collect();
            assert_eq!(spec.name, words.join(" "), "{}", spec.usage);
            let usage: Vec<&str> = spec.usage.split_whitespace().collect();
            assert_eq!(usage.len(), spec.form.len(), "{}", spec.usage);
            for (typed, word) in usage.into_iter().zip(spec.form) {
                match word {
                    CommandWord::Word(word) => assert_eq!(typed, *word, "{}", spec.usage),
                    CommandWord::Need(_) | CommandWord::NeedRest(_) => {
                        assert!(typed.starts_with('<'), "{}", spec.usage);
                    }
                    CommandWord::May(_) | CommandWord::Rest(_) => {
                        assert!(typed.starts_with('['), "{}", spec.usage);
                    }
                }
            }
        }
    }

    /// Every live token a catalog argument names is phrased for `help`. The
    /// fallback exists so a token cannot panic; a shipped token using it is a
    /// command asking the player for "a value the world knows".
    #[test]
    fn every_live_token_is_phrased_for_help() {
        for token in live::ALL {
            assert_ne!(live::noun(token), live::UNNAMED, "{token} has no noun");
        }
        for spec in COMMAND_CATALOG {
            for arg in spec.args() {
                if let Some(token) = arg.live_token() {
                    assert!(
                        live::ALL.contains(&token),
                        "{} names the unlisted token '{token}'",
                        spec.name,
                    );
                }
            }
        }
    }

    /// A line that stops early or runs past a command says which, and never
    /// blames the player for a word they did not type.
    #[test]
    fn a_malformed_line_says_whether_it_is_short_or_wrong() {
        let specs = command_shell_specs();
        let headline = |line: &str| {
            let CommandOutcome::Answer(result) = resolve_command_line(line, specs) else {
                panic!("{line} is answered by the catalog");
            };
            result.detail
        };
        assert_eq!(headline("bind"), "bind: incomplete command");
        assert_eq!(
            headline("research unlock"),
            "research unlock: incomplete command"
        );
        assert_eq!(
            headline("ammo interceptor refill turret nope"),
            "ammo refill: unexpected 'nope'",
        );
        assert_eq!(
            headline("credits @player drop 5"),
            "credits: unexpected 'drop'"
        );
    }

    /// A read and a cheat on one noun are told apart by the line alone, so the
    /// permission class is settled before anything runs.
    #[test]
    fn one_noun_resolves_to_the_class_of_the_operation_typed() {
        let specs = command_shell_specs();
        for (line, name, class) in [
            ("credits", "credits", CommandClass::ReadOnly),
            ("credits @player", "credits", CommandClass::ReadOnly),
            ("credits @player add -5", "credits add", CommandClass::Cheat),
            ("credits @player set 5", "credits set", CommandClass::Cheat),
            ("research base/pdc_ammo", "research", CommandClass::ReadOnly),
            (
                "research unlock base/pdc_ammo",
                "research unlock",
                CommandClass::Cheat,
            ),
            ("encounters", "encounters", CommandClass::ReadOnly),
            (
                "encounter start base/x",
                "encounter start",
                CommandClass::Cheat,
            ),
            ("cheats status", "cheats status", CommandClass::ReadOnly),
            ("cheats enable", "cheats enable", CommandClass::Cheat),
            ("bind flight.mine F1", "bind", CommandClass::Setting),
            (
                "bind reset flight.mine",
                "bind reset",
                CommandClass::Setting,
            ),
            ("scenario", "scenario", CommandClass::ReadOnly),
            ("scenario load x", "scenario load", CommandClass::Utility),
        ] {
            let CommandOutcome::Invoke(invocation) = resolve_command_line(line, specs) else {
                panic!("`{line}` dispatches");
            };
            assert_eq!((invocation.name, invocation.class), (name, class), "{line}");
        }
    }

    /// No retired line runs: each one is an error, not a new command that
    /// reads its words differently.
    #[test]
    fn a_retired_line_is_an_error() {
        let specs = command_shell_specs();
        for line in [
            "item give @player HullPlate 12",
            "credits give @player 5",
            "credits set @player 5",
            "ammo refill @player",
            "ammo refill section @player turret_port",
            "ammo infinite @player on",
            "encounter",
            "encounter base/distress_call",
            "variable gates_cleared",
            "commands readonly",
        ] {
            match resolve_command_line(line, specs) {
                CommandOutcome::Answer(result) => {
                    assert_eq!(result.status, CommandStatus::Error, "{line}");
                }
                CommandOutcome::Invoke(invocation) => {
                    panic!("`{line}` ran as `{}`", invocation.name)
                }
            }
        }
    }

    /// `help` alone has to teach the shell, not just name it: the catalog, and
    /// the prompt keys that are not commands and so have no catalog row.
    #[test]
    fn bare_help_lists_the_catalog_and_the_prompt_keys() {
        let specs = command_shell_specs();
        let CommandOutcome::Answer(result) = resolve_command_line("help", specs) else {
            panic!("help is answered by the catalog");
        };
        let text: Vec<&str> = result.rows.iter().map(|row| row.text.as_str()).collect();
        for spec in COMMAND_CATALOG {
            assert!(
                text.iter().any(|row| row.contains(spec.usage)),
                "help does not list {}",
                spec.name,
            );
        }
        for group in CommandGroupType::ALL {
            assert!(
                text.iter()
                    .any(|row| row.starts_with(&group.label().to_uppercase())),
                "help does not head the {} group",
                group.label(),
            );
        }
        assert!(text.iter().any(|row| row.contains("Tab")), "help names Tab");
    }

    /// `help <command>` says what each argument POSITION accepts, in order, so
    /// the player knows a section is addressed by its ship.
    #[test]
    fn one_commands_help_describes_each_argument() {
        let rows = usage_rows("section");
        let text: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
        assert!(
            text.iter().any(|row| row.contains(live::noun(live::SHIP))),
            "the first argument is a ship: {text:?}",
        );
        assert!(
            text.iter()
                .any(|row| row.contains(live::noun(live::SECTION))),
            "the second is a section on it: {text:?}",
        );
    }

    /// Every catalog row is reachable by the parser under its own name, and the
    /// classes agree between the catalog and what the parser hands the
    /// dispatcher. A command that parses to a different class than it documents
    /// would be armed (or not) by the wrong rule.
    #[test]
    fn every_catalogued_command_parses_back_to_its_own_class() {
        let specs = command_shell_specs();
        for spec in COMMAND_CATALOG {
            // The form with a dummy word in each required argument.
            let line: Vec<&str> = spec
                .form
                .iter()
                .filter_map(|word| match word {
                    CommandWord::Word(word) => Some(*word),
                    CommandWord::Need(_) | CommandWord::NeedRest(_) => Some("x"),
                    CommandWord::May(_) | CommandWord::Rest(_) => None,
                })
                .collect();
            let line = line.join(" ");
            match resolve_command_line(&line, specs) {
                CommandOutcome::Invoke(invocation) => {
                    assert_eq!(invocation.name, spec.name);
                    assert_eq!(invocation.class, spec.class, "{}", spec.name);
                }
                // These answer from the catalog itself.
                CommandOutcome::Answer(result) => assert!(
                    matches!(spec.name, "help" | "commands" | "version"),
                    "{} answered instead of dispatching: {result:?}",
                    spec.name,
                ),
            }
        }
    }

    /// Help derives from the catalog, so every command has a usage block, and a
    /// cheat is tagged in it and in the listing - and nothing else is.
    #[test]
    fn every_command_documents_its_usage_and_only_cheats_are_tagged() {
        let listing = command_list_rows(None);
        for spec in COMMAND_CATALOG {
            let rows = usage_rows(spec.name);
            let text: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
            assert!(
                text.iter().any(|row| row.contains(spec.usage)),
                "{} prints its usage",
                spec.name
            );
            let cheat = spec.class == CommandClass::Cheat;
            let title = command_block(spec).remove(0).text;
            assert_eq!(title.contains(CHEAT_TAG), cheat, "{title}");
            let listed = listing
                .iter()
                .find(|row| listed_usage(&row.text) == Some(spec.usage))
                .unwrap_or_else(|| panic!("{} is not listed", spec.usage));
            assert_eq!(listed.text.contains(CHEAT_TAG), cheat, "{}", listed.text);
            assert!(
                !spec.examples.is_empty(),
                "{} carries at least one example",
                spec.name
            );
        }
        // The listing covers the whole catalog and nothing else.
        let listed = listing
            .into_iter()
            .filter(|row| row.text.starts_with("  ") && !row.text.starts_with("  Type"))
            .count();
        assert_eq!(listed, command_registry_count());
    }

    /// The ack vocabulary is the class labels, `action` among them, and an
    /// action lists in the normal group: it never needs arming.
    #[test]
    fn the_ack_classes_are_five_words_and_an_action_is_normal() {
        let labels: Vec<&str> = [
            CommandClass::Utility,
            CommandClass::ReadOnly,
            CommandClass::Setting,
            CommandClass::Cheat,
            CommandClass::Action,
        ]
        .into_iter()
        .map(CommandClass::label)
        .collect();
        assert_eq!(
            labels,
            ["utility", "readonly", "setting", "cheat", "action"]
        );
        assert_eq!(CommandClass::Action.group(), CommandGroupType::Normal);
    }

    /// A cheat is refused before arming, and the refusal is part of the
    /// documented block rather than a surprise at the prompt.
    #[test]
    fn cheat_help_warns_that_arming_is_required() {
        let rows = usage_rows("ammo infinite");
        assert!(
            rows.iter().any(|row| row.text.contains("cheats enable")),
            "a cheat's help says what arms it",
        );
        // Arming itself must not tell the player to arm first.
        let arming = usage_rows("cheats enable");
        assert!(
            !arming.iter().any(|row| row.text.contains("Refused until")),
            "`cheats enable` is the arming act, not a gated cheat",
        );
    }

    /// A noun alone lists what it could have been instead of dead-ending on
    /// "command not found", and `help` on it explains every one of them.
    #[test]
    fn a_noun_alone_lists_its_commands() {
        let specs = command_shell_specs();
        let answer = |line: &str| match resolve_command_line(line, specs) {
            CommandOutcome::Answer(result) => result,
            CommandOutcome::Invoke(_) => panic!("`{line}` is not a runnable command"),
        };
        let usages = [
            "ammo <ship> refill [section]",
            "ammo <ship> infinite <on|off>",
        ];
        for (line, status) in [
            ("ammo", CommandStatus::Error),
            ("help ammo", CommandStatus::Ok),
            ("ammo help", CommandStatus::Ok),
        ] {
            let result = answer(line);
            assert_eq!(result.status, status, "{line}");
            for usage in usages {
                assert!(
                    result.rows.iter().any(|row| row.text.contains(usage)),
                    "`{line}` does not print `{usage}`",
                );
            }
        }
    }

    /// `commands cheat` lists the cheats and nothing else; an unknown group
    /// names the ones that exist rather than printing an empty list.
    #[test]
    fn commands_filters_by_group_and_refuses_an_unknown_one() {
        let specs = command_shell_specs();
        let CommandOutcome::Answer(cheats) = resolve_command_line("commands cheat", specs) else {
            panic!("`commands` answers from the catalog");
        };
        assert_eq!(cheats.status, CommandStatus::Ok);
        for spec in COMMAND_CATALOG {
            let listed = cheats
                .rows
                .iter()
                .any(|row| listed_usage(&row.text) == Some(spec.usage));
            assert_eq!(listed, spec.class == CommandClass::Cheat, "{}", spec.name);
        }
        let CommandOutcome::Answer(bad) = resolve_command_line("commands nonsense", specs) else {
            panic!("an unknown group is answered, not dispatched");
        };
        assert_eq!(bad.status, CommandStatus::Error);
        assert!(bad.detail.contains("cheat"), "{}", bad.detail);
    }

    fn listed_usage(row: &str) -> Option<&str> {
        row.strip_prefix("  ")?
            .split_once("  ")
            .map(|(usage, _)| usage)
    }

    /// The introduction reports the computed registry count and the live cheat
    /// mark rather than a written-down number.
    #[test]
    fn the_intro_reports_the_computed_registry_and_cheat_state() {
        let clean = command_intro_rows("tutorial / paused", false);
        let text = |rows: &[TerminalRow]| {
            rows.iter()
                .map(|row| row.text.clone())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let clean_text = text(&clean);
        assert!(clean_text.contains(&format!(
            "REGISTRY ..... {} commands / ready",
            COMMAND_CATALOG.len()
        )));
        assert!(clean_text.contains("WORLD ........ tutorial / paused"));
        assert!(clean_text.contains("CHEATS ....... disabled / run clean"));
        assert!(
            clean_text.contains(&format!("NOVA OS v{}", nova_info::APP_VERSION)),
            "the header reads the build version, never a literal",
        );

        let armed = command_intro_rows("main menu / idle", true);
        assert!(text(&armed).contains("CHEATS ....... enabled / run marked"));
        assert_eq!(
            armed
                .iter()
                .find(|row| row.text.starts_with("CHEATS"))
                .map(|row| row.kind),
            Some(TerminalRowKind::Warn),
            "an armed run says so in amber",
        );
    }
}

/// `CommandClass`, the catalog and its spec, the shared parse entry point and
/// the structured result both front ends receive.
pub mod prelude {
    pub use super::{
        command_intro_rows, command_list_rows, command_registry_count, command_shell_specs,
        command_spec, resolve_command_line, usage_rows, CommandChannel, CommandClass, CommandError,
        CommandGroupType, CommandOutcome, CommandResult, CommandSource, CommandSpec, CommandStatus,
        COMMAND_CATALOG,
    };
}

/// The channel line one queued command came in on.
///
/// The CRT is not a source here: a typed command reaches the dispatcher through
/// [`CommandTerminal::take_pending_command`](crate::terminal::CommandTerminal::take_pending_command)
/// and its answer goes straight to the scrollback. This queue exists for the
/// callers whose answer has to be addressed back to a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSource {
    /// The channel line's sequence, echoed back on the acknowledgement.
    pub seq: u64,
}

/// One command waiting for the dispatcher, and one answer waiting for its
/// caller.
///
/// The queue exists so the process channel can drive the same dispatcher as the
/// CRT without either front end depending on the other, or on the gameplay
/// crates the dispatcher needs. `nova_command` owns the language; whoever owns the
/// world drains this.
#[derive(Resource, Debug, Default)]
pub struct CommandChannel {
    pending: Vec<(CommandSource, CommandInvocation)>,
    answers: Vec<(CommandSource, CommandResult)>,
}

impl CommandChannel {
    /// Queue an invocation for the dispatcher.
    pub fn submit(&mut self, source: CommandSource, invocation: CommandInvocation) {
        self.pending.push((source, invocation));
    }

    /// Queue an answer the dispatcher never had to run - a parse refusal, or a
    /// `help` the catalog answered on its own.
    pub fn answer(&mut self, source: CommandSource, result: CommandResult) {
        self.answers.push((source, result));
    }

    /// Take everything waiting to run. The dispatcher's half.
    pub fn drain_pending(&mut self) -> Vec<(CommandSource, CommandInvocation)> {
        std::mem::take(&mut self.pending)
    }

    /// Take every answer waiting to be acknowledged. The front end's half.
    pub fn drain_answers(&mut self) -> Vec<(CommandSource, CommandResult)> {
        std::mem::take(&mut self.answers)
    }

    /// Whether anything is waiting to run.
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }
}
