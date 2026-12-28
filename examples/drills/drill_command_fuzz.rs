//! drill_command_fuzz: thousands of shell lines, good, half good and garbage.
//!
//! The command shell reaches almost every system by name, so a fuzzer at the
//! shell is a fuzzer of the game. Each line is parsed, resolved against the
//! live world and run at once. The lines start as ones a player would type,
//! then lose words and letters, then are noise, then are cheats with absurd
//! numbers. What it is after is a panic behind a line the parser let through,
//! and the cost of the listings that walk the whole world.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// The start role of the world.
const ROLE: &str = "base/bounty_hunter";
/// Lines that only read. A `status` is cheap; `contacts` and `sections` walk
/// the world.
const READS: [&str; 24] = [
    "help",
    "commands",
    "version",
    "status",
    "scenario",
    "worlds",
    "ships",
    "ship @player",
    "stations",
    "sections @player",
    "inventory",
    "credits",
    "research",
    "where",
    "objectives",
    "log",
    "variables",
    "bindings",
    "settings",
    "contacts",
    "recipes",
    "workers",
    "jobs",
    "market",
];
/// Lines that act. None of them ends the run, resizes the window or rebinds a
/// key.
const ACTS: [&str; 20] = [
    "lock AST-1",
    "goto",
    "stop",
    "flight undock",
    "flight dock",
    "craft base/iron_plate 3",
    "craft base/pdc_round 99",
    "research start base/pdc_ammo",
    "research cancel base/pdc_ammo",
    "research move base/pdc_ammo first",
    "job accept 1",
    "job refresh 1",
    "job drop JOB-1",
    "job hand-in JOB-1",
    "buy 1 Hull Plate",
    "sell 1 Hull Plate",
    "graphics low",
    "graphics high",
    "volume music 0.2",
    "volume master 1",
];
/// Cheats, `{n}` standing for a number from [`NUMBERS`].
const CHEATS: [&str; 18] = [
    "cheats enable",
    "give @player base/HullPlate {n}",
    "give @player base/PdcRound {n}",
    "take @player base/HullPlate {n}",
    "credits @player add {n}",
    "credits @player set {n}",
    "ammo @player refill",
    "ammo @player infinite on",
    "ammo @player infinite off",
    "rcs @player refill",
    "repair @player",
    "research unlock base/pdc_ammo",
    "research unlock base/heavy_railgun",
    "encounter start base/ambush",
    "encounter start base/derelict_find",
    "teleport @player to sector_0_0_0 {n} {n} {n}",
    "teleport @player near @lock",
    "undock @player",
];
/// Numbers a careful parser has to think about.
const NUMBERS: [&str; 14] = [
    "0",
    "1",
    "-1",
    "4294967295",
    "4294967296",
    "1e30",
    "-1e30",
    "NaN",
    "inf",
    "0.5",
    "007",
    "99999999999999999999",
    "",
    "1,000",
];
/// Letters the garbage is made of.
const NOISE: [char; 20] = [
    'a',
    'Z',
    '0',
    '9',
    ' ',
    ' ',
    '\t',
    '"',
    '\'',
    '@',
    '/',
    '-',
    '.',
    ';',
    '\\',
    '{',
    '%',
    '\u{e9}',
    '\u{1f680}',
    '\0',
];

/// How many lines the drill ran and how many were accepted.
#[derive(Resource, Default)]
struct Lines {
    run: u32,
    accepted: u32,
}

fn main() -> AppExit {
    Drill::new(
        "drill_command_fuzz",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Lines>();
    })
    .hold("a quiet shell", 20.0)
    .act("read everything", 45.0, |world, beat| {
        for lane in 0..4 {
            let n = beat.frame * 4 + lane;
            say(world, READS[n as usize % READS.len()]);
        }
    })
    .act("act on everything", 45.0, |world, beat| {
        for lane in 0..4 {
            say_one_of(world, &ACTS, beat.frame, lane);
        }
    })
    .enter(|world| report(world, "after the reads"))
    .act("garbage", 40.0, |world, beat| {
        for lane in 0..20 {
            let line = garbage(beat.frame, lane);
            say(world, &line);
        }
    })
    .act("half of a good line", 50.0, |world, beat| {
        for lane in 0..12 {
            let line = damaged(beat.frame, lane);
            say(world, &line);
        }
    })
    .enter(|world| report(world, "after the garbage"))
    .act("cheats with absurd numbers", 50.0, |world, beat| {
        for lane in 0..6 {
            if let Some(cheat) = kit::pick(&CHEATS, beat.frame, lane) {
                let line = with_numbers(cheat, beat.frame, lane);
                say(world, &line);
            }
        }
    })
    .act("typed into the monitor", 40.0, |world, beat| {
        if beat.every(2.0) {
            kit::show(world, PauseStates::Commands);
        }
        match beat.frame % 6 {
            0 => {
                let line = damaged(beat.frame, 1);
                type_text(line)(world);
            }
            2 => press_edit_key(Key::Tab)(world),
            4 => press_edit_key(Key::Enter)(world),
            _ => {}
        }
        if beat.every(7.0) {
            kit::open_pane(world, InterfacePaneType::Inventory);
        }
    })
    .enter(|world| report(world, "after the cheats"))
    .act("a quiet shell again", 45.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
            kit::get_back_in_flight(world, ROLE, false);
        }
    })
    .enter(|world| report(world, "at the end"))
    .check("the shell took thousands of lines", |world| {
        let lines = world.resource::<Lines>();
        let read = format!("{} lines, {} accepted", lines.run, lines.accepted);
        kit::claim(lines.run >= 5_000 && lines.accepted > 0, read)
    })
    .check("the shell still answers", |world| {
        if kit::sh(world, "status") {
            Ok("status answered".into())
        } else {
            Err("status was refused".into())
        }
    })
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

fn say(world: &mut World, line: &str) {
    let accepted = kit::sh(world, line);
    let mut lines = world.resource_mut::<Lines>();
    lines.run += 1;
    lines.accepted += u32::from(accepted);
}

fn say_one_of(world: &mut World, list: &[&str], n: u32, lane: u32) {
    if let Some(line) = kit::pick(list, n, lane) {
        say(world, line);
    }
}

fn report(world: &mut World, when: &str) {
    let lines = world.resource::<Lines>();
    let read = format!("{when}: {} lines, {} accepted", lines.run, lines.accepted);
    mark(world, read);
}

/// A line of up to 60 letters of noise, now and then a very long one.
fn garbage(n: u32, lane: u32) -> String {
    let long = kit::dice(n, lane + 100) > 0.99;
    let len = (kit::dice(n, lane) * if long { 5_000.0 } else { 60.0 }) as u32;
    (0..len)
        .filter_map(|at| kit::pick(&NOISE, n.wrapping_mul(31).wrapping_add(at), lane + 7))
        .collect()
}

/// A good line with a word lost, doubled, swapped or cut short.
fn damaged(n: u32, lane: u32) -> String {
    let list: &[&str] = match n % 3 {
        0 => &READS,
        1 => &ACTS,
        _ => &CHEATS,
    };
    let line = kit::pick(list, n, lane).copied().unwrap_or_default();
    let line = with_numbers(line, n, lane);
    let mut words: Vec<&str> = line.split_whitespace().collect();
    let at = (kit::dice(n, lane + 50) * words.len() as f32) as usize;
    if at >= words.len() {
        return line;
    }
    match (kit::dice(n, lane + 60) * 4.0) as u32 {
        0 => {
            words.remove(at);
        }
        1 => words.insert(at, words[at]),
        2 => words.swap(0, at),
        _ => words[at] = &words[at][..words[at].len() / 2],
    }
    words.join(" ")
}

/// `line` with each `{n}` replaced by a number of its own.
fn with_numbers(line: &str, n: u32, lane: u32) -> String {
    let mut out = line.to_string();
    let mut turn = 0;
    while out.contains("{n}") {
        let number = kit::pick(&NUMBERS, n + turn, lane + 90)
            .copied()
            .unwrap_or("1");
        out = out.replacen("{n}", number, 1);
        turn += 1;
    }
    out
}
