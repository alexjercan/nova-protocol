//! drill_mod_toggle: mods switched on and off, in chains and against each other.
//!
//! Six small mods of the drill's own stand beside the shipped example mod. The
//! drill keeps its own account of which mods must be on and what each must
//! bring, and after every press it compares that account with the item, recipe,
//! research, section, scenario, station, role, encounter and music catalogs,
//! with the rows of the Mods screen and with the stored set.
//!
//! The game has no way to reorder mods by hand: a mod loads after what it
//! needs, else in the order of the installed list. So the drill rewrites that
//! list, and the content must stay the same in every order.
#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use bevy::{prelude::*, ui_widgets::Activate};
use drill::{kit, mark, Beat, Boot, Drill};
use nova_assets::{mod_cache, mod_prefs};
use nova_protocol::prelude::*;
use nova_ui::prelude::ThemedCheckbox;

/// Real seconds a press gets before its result is read, and until it is given
/// up. The second is a bound on a hang, not a claim on speed.
const SETTLE: f32 = 0.7;
const PATIENCE: f32 = 25.0;
/// Frames that must pass as well: a merge can fill one long frame.
const SETTLE_FRAMES: u32 = 8;
/// Real seconds a mod's own scenario is played.
const PLAY_SECS: f32 = 4.0;

const EXAMPLE: &str = "example";
const ALPHA: &str = "drill_alpha";
const BETA: &str = "drill_beta";
const GAMMA: &str = "drill_gamma";
const LOOSE: &str = "drill_loose";
const RIVAL: &str = "drill_rival";
const BROKEN: &str = "drill_broken";

/// The drill's own mods in install order, each with what it needs.
const OWN: [(&str, &[&str]); 6] = [
    (ALPHA, &[]),
    (BETA, &[ALPHA]),
    (GAMMA, &[BETA]),
    (LOOSE, &[]),
    (RIVAL, &[]),
    (BROKEN, &[]),
];

const EXAMPLE_SCENARIOS: [&str; 5] = [
    "example/arena",
    "example/menu",
    "example/bounds",
    "example/prospect",
    "example/survey",
];

fn main() -> AppExit {
    Drill::new("drill_mod_toggle", Boot::Menu)
        .setup(|app| {
            // The engine has moved the mod cache into this run's profile, and
            // the game reads the installed list when it starts.
            for (id, needs) in OWN {
                mod_cache::install_local(id, "1.0.0", &bundle_name(id), &files_of(id, needs, 1))
                    .expect("drill: the run's own mod cache must take a mod");
            }
            app.init_resource::<Route>();
        })
        .act("each mod by itself", 60.0, run_the_route)
        .enter(|world| {
            let mut steps = vec![Step::Open, Step::Clear];
            for id in [ALPHA, LOOSE, RIVAL, EXAMPLE] {
                steps.push(Step::Flip(id, Press::Box));
                steps.push(Step::Flip(id, Press::Details));
            }
            // Two at once, and off in the order they went on.
            steps.push(Step::Flip(LOOSE, Press::Details));
            steps.push(Step::Flip(EXAMPLE, Press::Box));
            steps.push(Step::Flip(LOOSE, Press::Box));
            steps.push(Step::Flip(EXAMPLE, Press::Details));
            start(world, steps);
        })
        .check("content comes and goes with its mod", |world| {
            let book = &world.resource::<Route>().book;
            told(
                book,
                book.flips >= 24 && book.looks >= book.flips,
                format!("{} presses, {} looks", book.flips, book.looks),
            )
        })
        .act("chains, fights and a broken mod", 75.0, run_the_route)
        .enter(|world| {
            start(
                world,
                vec![
                    Step::Open,
                    Step::Clear,
                    // One press brings the whole chain.
                    Step::Flip(GAMMA, Press::Box),
                    // What another needs stays on.
                    Step::Flip(ALPHA, Press::Details),
                    Step::Flip(BETA, Press::Box),
                    Step::Flip(GAMMA, Press::Details),
                    Step::Flip(ALPHA, Press::Box),
                    Step::Flip(BETA, Press::Details),
                    Step::Flip(ALPHA, Press::Box),
                    // Two strangers that change one item go out together.
                    Step::Flip(RIVAL, Press::Box),
                    Step::Flip(ALPHA, Press::Details),
                    Step::Acknowledge,
                    // One that changes an item nobody has goes out alone.
                    Step::Flip(LOOSE, Press::Box),
                    Step::Flip(BROKEN, Press::Details),
                    Step::Acknowledge,
                    Step::Back,
                ],
            );
        })
        .check("a mod another needs can not be switched off", |world| {
            let book = &world.resource::<Route>().book;
            told(
                book,
                book.held >= 6 && book.brought >= 2,
                format!(
                    "{} presses held back, {} chains brought by one press",
                    book.held, book.brought
                ),
            )
        })
        .check(
            "mods that can not load are switched off and named",
            |world| {
                let book = &world.resource::<Route>().book;
                told(
                    book,
                    book.put_out >= 6 && book.reports >= 4,
                    format!(
                        "{} mods put out, {} reports read",
                        book.put_out, book.reports
                    ),
                )
            },
        )
        .act("the list in other orders", 80.0, run_the_route)
        .enter(|world| {
            start(
                world,
                vec![
                    Step::Open,
                    Step::Clear,
                    Step::Flip(GAMMA, Press::Box),
                    Step::Flip(LOOSE, Press::Box),
                    Step::Order([BROKEN, RIVAL, LOOSE, GAMMA, BETA, ALPHA]),
                    Step::Back,
                    Step::Open,
                    Step::Look,
                    Step::Order([GAMMA, ALPHA, RIVAL, BETA, BROKEN, LOOSE]),
                    Step::Back,
                    Step::Open,
                    Step::Look,
                    Step::Order([ALPHA, BETA, GAMMA, LOOSE, RIVAL, BROKEN]),
                    Step::Back,
                ],
            );
        })
        .check("every order gives the same content", |world| {
            let route = world.resource::<Route>();
            let most = route
                .digests
                .values()
                .map(|seen| seen.orders.len())
                .max()
                .unwrap_or_default();
            told(
                &route.book,
                route.book.orders >= 3 && most >= 3,
                format!(
                    "{} lists written, one set of mods seen in {most} orders",
                    route.book.orders
                ),
            )
        })
        .act("mods come, change and go", 75.0, run_the_route)
        .enter(|world| {
            start(
                world,
                vec![
                    Step::Open,
                    Step::Clear,
                    Step::Flip(LOOSE, Press::Box),
                    Step::Put(2),
                    Step::Back,
                    Step::Open,
                    Step::Look,
                    Step::Take,
                    Step::Back,
                    Step::NoRow("drill_loose/run"),
                    Step::Put(1),
                    Step::Open,
                    Step::Back,
                    Step::Open,
                    Step::Look,
                ],
            );
        })
        .check(
            "a new version replaces the old and a removed mod is gone",
            |world| {
                let book = &world.resource::<Route>().book;
                told(
                    book,
                    book.puts >= 2 && book.takes >= 1 && book.absent >= 1,
                    format!(
                        "{} installs, {} removals, {} rows looked for in vain",
                        book.puts, book.takes, book.absent
                    ),
                )
            },
        )
        .act("play what they bring", 80.0, run_the_route)
        .enter(|world| {
            start(
                world,
                vec![
                    Step::Open,
                    Step::Clear,
                    Step::Flip(BETA, Press::Box),
                    Step::Flip(EXAMPLE, Press::Details),
                    Step::Back,
                    Step::Play("drill_alpha/run"),
                    Step::Play("example/arena"),
                    Step::Play("drill_beta/run"),
                    Step::Open,
                    Step::Clear,
                    Step::Back,
                    Step::NoRow("drill_alpha/run"),
                    Step::NoRow("example/arena"),
                ],
            );
        })
        .check("a mod's scenarios play while it is on", |world| {
            let book = &world.resource::<Route>().book;
            let each = ["drill_alpha/run", "example/arena", "drill_beta/run"]
                .iter()
                .all(|id| book.played.contains_key(*id));
            told(
                book,
                each && book.absent >= 2,
                format!("played {:?}, {} rows gone", book.played, book.absent),
            )
        })
        .act("back to the base game", 20.0, |world, beat| {
            if world.resource::<Route>().rounds == 0 {
                run_the_route(world, beat);
            }
        })
        .enter(|world| start(world, vec![Step::Open, Step::Clear, Step::Back]))
        .check("nothing of the mods is left", |world| {
            let route = world.resource::<Route>();
            let wrong = route.differences(world);
            let round = route.rounds;
            kit::claim(
                round == 1 && route.on.is_empty() && wrong.is_empty(),
                format!("round {round}, on {:?}, wrong {wrong:?}", route.on),
            )
        })
        .check("one set of mods always makes one catalog", |world| {
            let route = world.resource::<Route>();
            let torn: Vec<&String> = route
                .digests
                .iter()
                .filter(|(_, seen)| seen.digests.len() != 1)
                .map(|(set, _)| set)
                .collect();
            let apart: BTreeSet<u64> = route
                .digests
                .values()
                .flat_map(|seen| seen.digests.iter().copied())
                .collect();
            kit::claim(
                torn.is_empty() && route.digests.len() >= 8 && apart.len() == route.digests.len(),
                format!(
                    "{} sets of mods, {} catalogs, sets with two catalogs {torn:?}",
                    route.digests.len(),
                    apart.len()
                ),
            )
        })
        .check("the menu is back", kit::the_menu_is_back)
        .run()
}

/// Pass when `enough` was done and no step found a fault.
fn told(book: &Book, enough: bool, what: String) -> Result<String, String> {
    kit::claim(
        enough && book.faults.is_empty(),
        format!("{what}, faults {:?}", book.faults),
    )
}

// ---- The drill's own mods ----

fn bundle_name(id: &str) -> String {
    format!("{id}.bundle.nova")
}

/// The files of the mod `id`: a manifest and one `.nova` file.
fn files_of(id: &str, needs: &[&str], version: u32) -> Vec<(String, Vec<u8>)> {
    let bundle = format!(
        "bundle {{\n    content = [\"{id}.nova\"],\n    meta = {{\n        name = \"{id}\",\n        \
         description = \"A mod of the toggle drill.\",\n        author = \"drill\",\n        \
         version = \"{version}.0.0\",\n        dependencies = {needs:?},\n    }},\n}}\n"
    );
    vec![
        (bundle_name(id), bundle.into_bytes()),
        (format!("{id}.nova"), nova_of(id, version).into_bytes()),
    ]
}

fn nova_of(id: &str, version: u32) -> String {
    let header = format!("mod \"{id}\"\n\n");
    let gem = |name: &str| item(&format!("{id}/gem"), name, "material", 1000, 20);
    // The same mass and price as the base plate, so no recipe changes value.
    let plate = |name: &str| item("base/HullPlate", name, "repair", 10000, 28);
    let body = match id {
        ALPHA => gem("Alpha gem") + &plate("Alpha plate") + &scenario(id),
        BETA => {
            gem("Beta gem")
                + &plate("Beta plate")
                + &item(
                    "drill_alpha/gem",
                    "Alpha gem, cut by beta",
                    "material",
                    1000,
                    20,
                )
                + &scenario(id)
        }
        GAMMA => {
            gem("Gamma gem")
                + &item(
                    "drill_alpha/gem",
                    "Alpha gem, cut by gamma",
                    "material",
                    1000,
                    20,
                )
        }
        LOOSE if version == 1 => gem("Loose gem") + &scenario(id),
        LOOSE => {
            gem("Loose gem, second cut")
                + &item("drill_loose/spare", "Spare gem", "material", 1000, 20)
                + &scenario(id)
        }
        RIVAL => gem("Rival gem") + &plate("Rival plate"),
        BROKEN => gem("Broken gem") + &item("base/NoSuchPlate", "No plate", "repair", 10000, 28),
        other => panic!("drill: no mod '{other}'"),
    };
    header + &body
}

fn item(id: &str, name: &str, category: &str, mass_g: u32, price: u32) -> String {
    format!(
        "item {id} {{\n  name = \"{name}\"\n  description = \"Made by the toggle drill.\"\n  \
         category = {category}\n  mass_g = {mass_g}\n  target_price_cr = {price}\n}}\n\n"
    )
}

/// An empty scene whose script leaves a number behind, so a run proves that
/// the mod's own script ran.
fn scenario(id: &str) -> String {
    format!(
        "scenario {id}/run {{\n  name = \"Run of {id}\"\n  \
         description = \"An empty scene of the toggle drill.\"\n  role = chapter\n  \
         cubemap = \"dep://base/textures/cubemap.png\"\n  \
         world = void(interface = [map, hull, inventory])\n  on OnStart {{\n    \
         variable_set(key = \"{id}_ran\", expression = term(factor(literal(number(1)))))\n  \
         }}\n}}\n\n"
    )
}

// ---- The route ----

#[derive(Clone, Copy, Debug)]
enum Press {
    /// The box on the mod's row.
    Box,
    /// The button in the details of the selected mod.
    Details,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    /// Be on the menu with the Mods screen up.
    Open,
    /// Switch everything off, what needs another first.
    Clear,
    Flip(&'static str, Press),
    /// Compare again, with nothing pressed.
    Look,
    /// Read and close the report on mods that were put out.
    Acknowledge,
    /// Write the installed list in this order. [`Step::Back`] makes it count.
    Order([&'static str; 6]),
    /// Write this version of the loose mod. [`Step::Back`] makes it count.
    Put(u32),
    /// Uninstall the loose mod with its button.
    Take,
    /// Leave the Mods screen, which loads all content again.
    Back,
    Play(&'static str),
    /// The scenario must not be offered.
    NoRow(&'static str),
}

/// What one act counted.
#[derive(Default)]
struct Book {
    flips: u32,
    looks: u32,
    held: u32,
    brought: u32,
    put_out: u32,
    reports: u32,
    orders: u32,
    puts: u32,
    takes: u32,
    absent: u32,
    played: BTreeMap<String, u32>,
    faults: Vec<String>,
}

/// The catalogs one set of mods made, and the list orders it was seen in.
#[derive(Default)]
struct Seen {
    digests: BTreeSet<u64>,
    orders: BTreeSet<Vec<String>>,
}

/// The route of the act, and the drill's own account of the mods.
#[derive(Resource)]
struct Route {
    steps: Vec<Step>,
    at: usize,
    rounds: u32,
    stage: u32,
    since: f32,
    frames: u32,
    seen_loading: bool,
    book: Book,
    digests: BTreeMap<String, Seen>,
    /// Mods that must be on, `base` left out.
    on: BTreeSet<String>,
    /// Mods safe mode must have put out since the last content load.
    out: BTreeSet<String>,
    /// The installed list as the game last read it, and as it is on disk.
    list: Vec<String>,
    disk: Vec<String>,
    /// The version of the loose mod, read and on disk.
    loose: u32,
    loose_on_disk: u32,
    /// How many items the base game has.
    base_items: usize,
}

impl Default for Route {
    fn default() -> Self {
        let list: Vec<String> = OWN.iter().map(|(id, _)| id.to_string()).collect();
        Self {
            steps: Vec::new(),
            at: 0,
            rounds: 0,
            stage: 0,
            since: 0.0,
            frames: 0,
            seen_loading: false,
            book: Book::default(),
            digests: BTreeMap::new(),
            on: BTreeSet::new(),
            out: BTreeSet::new(),
            disk: list.clone(),
            list,
            loose: 1,
            loose_on_disk: 1,
            base_items: 0,
        }
    }
}

fn start(world: &mut World, steps: Vec<Step>) {
    if world.resource::<Route>().base_items == 0 {
        let items = world.resource::<GameItems>().iter().count();
        world.resource_mut::<Route>().base_items = items;
    }
    let mut route = world.resource_mut::<Route>();
    route.steps = steps;
    route.at = 0;
    route.rounds = 0;
    route.book = Book::default();
    route.go_to_stage(0);
}

fn run_the_route(world: &mut World, beat: Beat) {
    world.resource_scope(|world, mut route: Mut<Route>| {
        route.since += beat.dt;
        route.frames += 1;
        let step = route.steps[route.at];
        let mut done = route.take_step(world, step);
        if !done && route.since > PATIENCE {
            let wrong = route.differences(world);
            let what = format!("{step:?} stuck at {}: {wrong:?}", route.stage);
            route.fault(world, what);
            route.believe_the_game(world);
            done = true;
        }
        if done {
            route.at += 1;
            route.go_to_stage(0);
            if route.at == route.steps.len() {
                route.at = 0;
                route.rounds += 1;
                mark(world, format!("round {} of the route", route.rounds));
            }
        }
    });
}

impl Route {
    fn go_to_stage(&mut self, stage: u32) {
        self.stage = stage;
        self.since = 0.0;
        self.frames = 0;
        self.seen_loading = false;
    }

    fn fault(&mut self, world: &mut World, what: String) {
        mark(world, format!("fault: {what}"));
        self.book.faults.push(what);
    }

    /// Take the game's set after a fault, so one fault is told once.
    fn believe_the_game(&mut self, world: &World) {
        self.on = world.resource::<EnabledMods>().0.iter().cloned().collect();
        self.on.remove("base");
    }

    fn settled(&self) -> bool {
        self.since >= SETTLE && self.frames >= SETTLE_FRAMES
    }

    /// Whether the content is as the account says. A right answer is counted.
    fn compared(&mut self, world: &mut World) -> bool {
        if !self.settled() || !self.differences(world).is_empty() {
            return false;
        }
        self.book.looks += 1;
        let digest = world.resource::<LoadedSectionPacks>().digest.0;
        let set = format!("{:?} loose v{}", self.on, self.loose);
        // The version only tells sets apart while the mod is in one.
        let set = if self.on.contains(LOOSE) {
            set
        } else {
            format!("{:?}", self.on)
        };
        let list = self.list.clone();
        let seen = self.digests.entry(set).or_default();
        seen.digests.insert(digest);
        seen.orders.insert(list);
        true
    }

    fn take_step(&mut self, world: &mut World, step: Step) -> bool {
        match step {
            Step::Open => self.open(world),
            Step::Clear => self.clear(world),
            Step::Flip(id, press) => self.flip_step(world, id, press),
            Step::Look => self.compared(world),
            Step::Acknowledge => self.acknowledge(world),
            Step::Order(order) => {
                let records = mod_cache::read_index().expect("drill: the installed list is there");
                let sorted: Vec<_> = order
                    .iter()
                    .filter_map(|id| records.iter().find(|record| record.id == *id).cloned())
                    .collect();
                mod_cache::write_index(&sorted);
                self.disk = sorted.into_iter().map(|record| record.id).collect();
                self.book.orders += 1;
                true
            }
            Step::Put(version) => {
                let files = files_of(LOOSE, &[], version);
                let number = format!("{version}.0.0");
                mod_cache::replace_local(LOOSE, &number, &bundle_name(LOOSE), &files)
                    .expect("drill: the run's own mod cache must take a mod");
                if !self.disk.iter().any(|id| id == LOOSE) {
                    self.disk.push(LOOSE.to_string());
                }
                self.loose_on_disk = version;
                self.book.puts += 1;
                true
            }
            Step::Take => self.take_away(world),
            Step::Back => self.back(world),
            Step::Play(id) => self.play(world, id),
            Step::NoRow(id) => self.no_row(world, id),
        }
    }

    fn open(&mut self, world: &mut World) -> bool {
        if shown(world, "Mod Row: base") {
            return self.settled();
        }
        // The menu button also closes the screen, so it is pressed slowly.
        if self.frames % 60 == 1 {
            if kit::playing(world) {
                kit::leave_for_the_menu(world);
            } else if kit::on_the_menu(world) {
                kit::press(world, "Mods Button");
            }
        }
        false
    }

    fn clear(&mut self, world: &mut World) -> bool {
        if self.stage == 0 {
            let Some(id) = self
                .on
                .iter()
                .find(|id| {
                    !self
                        .on
                        .iter()
                        .any(|other| needs(other).contains(id.as_str()))
                })
                .cloned()
            else {
                return self.compared(world);
            };
            if press_the_box(world, &id) {
                self.account_for(&id);
                self.go_to_stage(1);
            }
            return false;
        }
        if self.compared(world) {
            self.go_to_stage(0);
        }
        false
    }

    fn flip_step(&mut self, world: &mut World, id: &str, press: Press) -> bool {
        match (self.stage, press) {
            (0, Press::Box) => {
                if press_the_box(world, id) {
                    self.account_for(id);
                    self.go_to_stage(2);
                }
                false
            }
            (0, Press::Details) => {
                if kit::press(world, &format!("Mod Row: {id}")) {
                    self.go_to_stage(1);
                }
                false
            }
            // The details follow the selected row a frame later.
            (1, _) => {
                if self.frames >= 4 && kit::press(world, "Mod Details Toggle Button") {
                    self.account_for(id);
                    self.go_to_stage(2);
                }
                false
            }
            _ => self.compared(world),
        }
    }

    /// Do to the account what one press on `id` must do to the game.
    fn account_for(&mut self, id: &str) {
        self.book.flips += 1;
        if self.on.contains(id) {
            if self.on.iter().any(|other| needs(other).contains(id)) {
                self.book.held += 1;
            } else {
                self.on.remove(id);
            }
            return;
        }
        let before = self.on.len();
        self.on.insert(id.to_string());
        self.on.extend(needs(id).into_iter().map(str::to_string));
        if self.on.len() > before + 1 {
            self.book.brought += 1;
        }
        self.put_out_what_can_not_load();
    }

    fn put_out_what_can_not_load(&mut self) {
        let mut out = BTreeSet::new();
        if self.on.contains(BROKEN) {
            out.insert(BROKEN.to_string());
        }
        // Alpha, and beta after it, change the plate the rival changes, and
        // neither side needs the other.
        if self.on.contains(RIVAL) && self.on.contains(ALPHA) {
            out.insert(RIVAL.to_string());
            out.insert(ALPHA.to_string());
        }
        let stranded: Vec<String> = self
            .on
            .iter()
            .filter(|id| {
                // One put out since the last load counts as gone, on or off.
                needs(id)
                    .iter()
                    .any(|need| out.contains(*need) || self.out.contains(*need))
            })
            .cloned()
            .collect();
        out.extend(stranded);
        self.book.put_out += out.len() as u32;
        self.on.retain(|id| !out.contains(id));
        self.out.extend(out);
    }

    fn acknowledge(&mut self, world: &mut World) -> bool {
        if self.stage == 0 {
            if kit::press(world, "Mods Disabled Acknowledge Button") {
                let reasons: Vec<String> = world
                    .resource::<ModQuarantine>()
                    .disabled
                    .iter()
                    .map(|gone| format!("{}: {}", gone.id, gone.reason))
                    .collect();
                mark(world, format!("put out: {reasons:?}"));
                self.go_to_stage(1);
            }
            return false;
        }
        let closed = self.settled() && !shown(world, "Mods Disabled Acknowledge Button");
        if closed {
            self.book.reports += 1;
        }
        closed
    }

    fn take_away(&mut self, world: &mut World) -> bool {
        match self.stage {
            0 => {
                if kit::press(world, &format!("Mod Row: {LOOSE}")) {
                    self.go_to_stage(1);
                }
            }
            1 => {
                if self.frames >= 4 && kit::press(world, "Mod Details Uninstall Button") {
                    self.go_to_stage(2);
                }
            }
            // The first press only asks.
            2 => {
                if self.settled() {
                    if !self.differences(world).is_empty() {
                        self.fault(world, "one press took the mod away".to_string());
                    }
                    if kit::press(world, "Mod Details Uninstall Button") {
                        self.on.remove(LOOSE);
                        self.list.retain(|id| id != LOOSE);
                        self.disk.retain(|id| id != LOOSE);
                        self.go_to_stage(3);
                    }
                }
            }
            _ => {
                if self.compared(world) {
                    let left = mod_cache::list_mod_files(LOOSE);
                    if !left.is_empty() {
                        self.fault(world, format!("files left on disk: {left:?}"));
                    }
                    self.book.takes += 1;
                    return true;
                }
            }
        }
        false
    }

    fn back(&mut self, world: &mut World) -> bool {
        if self.stage == 0 {
            if kit::press(world, "Mods Back Button") {
                self.list = self.disk.clone();
                self.loose = self.loose_on_disk;
                self.out.clear();
                self.go_to_stage(1);
            }
            return false;
        }
        if *world.resource::<State<GameStates>>().get() == GameStates::Loading {
            self.seen_loading = true;
            return false;
        }
        self.seen_loading && kit::on_the_menu(world) && self.compared(world)
    }

    fn play(&mut self, world: &mut World, id: &'static str) -> bool {
        match self.stage {
            0 => {
                if shown(world, &format!("Scenario Row: {id}")) {
                    kit::press(world, &format!("Scenario Row: {id}"));
                    self.go_to_stage(1);
                } else if self.frames % 60 == 1 && !shown(world, "Scenarios Back Button") {
                    kit::press(world, "Scenarios Button");
                }
            }
            1 => {
                if self.frames >= 4 && kit::press(world, "Scenario Play Button") {
                    self.go_to_stage(2);
                }
            }
            2 => {
                let live = world
                    .resource::<CurrentScenario>()
                    .0
                    .as_ref()
                    .is_some_and(|live| live.id == id);
                if live && kit::playing(world) {
                    self.go_to_stage(3);
                }
            }
            3 => {
                if self.since >= PLAY_SECS {
                    if let Some(of) = id.strip_suffix("/run") {
                        let ran = world
                            .resource::<NovaEventWorld>()
                            .get_variable(&format!("{of}_ran"))
                            .cloned();
                        if !matches!(ran, Some(VariableLiteral::Number(1.0))) {
                            self.fault(world, format!("the script of {id} left {ran:?}"));
                        }
                    }
                    *self.book.played.entry(id.to_string()).or_default() += 1;
                    self.go_to_stage(4);
                }
            }
            _ => {
                if kit::on_the_menu(world) {
                    return self.compared(world);
                }
                if self.frames % 60 == 1 {
                    kit::leave_for_the_menu(world);
                }
            }
        }
        false
    }

    fn no_row(&mut self, world: &mut World, id: &str) -> bool {
        if self.stage == 0 {
            if shown(world, "Scenarios Back Button") {
                self.go_to_stage(1);
            } else if self.frames % 60 == 1 && kit::on_the_menu(world) {
                kit::press(world, "Scenarios Button");
            }
            return false;
        }
        if !self.settled() {
            return false;
        }
        // The list itself must be up, or an empty screen would pass.
        let row = format!("Scenario Row: {id}");
        if named(world, "Scenario Row: base/main_01_wake_up") && !named(world, &row) {
            self.book.absent += 1;
        } else {
            self.fault(
                world,
                format!("{id} is still offered, or the list is empty"),
            );
        }
        kit::press(world, "Scenarios Back Button");
        true
    }

    /// What of the game is not as the account says.
    fn differences(&self, world: &World) -> Vec<String> {
        let is = the_content(world);
        let must = self.the_right_content();
        let mut wrong: Vec<String> = must
            .iter()
            .filter(|(key, value)| is.get(*key) != Some(*value))
            .map(|(key, value)| format!("{key} is {:?}, not {value}", is.get(key)))
            .collect();

        let mut on = self.on.clone();
        on.insert("base".to_string());
        let enabled: BTreeSet<String> = world.resource::<EnabledMods>().0.iter().cloned().collect();
        if enabled != on {
            wrong.push(format!("on are {enabled:?}, not {on:?}"));
        }
        let stored: Option<BTreeSet<String>> =
            mod_prefs::load_enabled_ids().map(|ids| ids.into_iter().collect());
        if stored.as_ref() != Some(&on) {
            wrong.push(format!("stored are {stored:?}, not {on:?}"));
        }
        let out: BTreeSet<String> = world
            .resource::<ModQuarantine>()
            .disabled
            .iter()
            .map(|gone| gone.id.clone())
            .collect();
        if out != self.out {
            wrong.push(format!("put out are {out:?}, not {:?}", self.out));
        }
        let mut rows = vec!["base".to_string(), EXAMPLE.to_string()];
        rows.extend(self.list.iter().cloned());
        let listed: Vec<String> = world
            .resource::<ModCatalog>()
            .0
            .iter()
            .map(|info| info.id.clone())
            .collect();
        if listed != rows {
            wrong.push(format!("the list is {listed:?}, not {rows:?}"));
        }
        for (id, checked) in the_boxes(world) {
            if checked != on.contains(&id) {
                wrong.push(format!("the box of {id} says {checked}"));
            }
        }
        wrong
    }

    /// Every entry the mods touch, as the mods that are on must leave it.
    fn the_right_content(&self) -> BTreeMap<String, String> {
        let on = |id: &str| self.on.contains(id);
        let mut right = BTreeMap::new();
        let mut put = |key: &str, value: &str| right.insert(key.to_string(), value.to_string());
        let either = |yes: bool, value: &'static str| if yes { value } else { NONE };

        put(
            "item base/HullPlate",
            if on(RIVAL) {
                "Rival plate"
            } else if on(BETA) {
                "Beta plate"
            } else if on(ALPHA) {
                "Alpha plate"
            } else {
                "Hull plate"
            },
        );
        put(
            "item drill_alpha/gem",
            if on(GAMMA) {
                "Alpha gem, cut by gamma"
            } else if on(BETA) {
                "Alpha gem, cut by beta"
            } else {
                either(on(ALPHA), "Alpha gem")
            },
        );
        let second = on(LOOSE) && self.loose == 2;
        put("item drill_beta/gem", either(on(BETA), "Beta gem"));
        put("item drill_gamma/gem", either(on(GAMMA), "Gamma gem"));
        put("item drill_rival/gem", either(on(RIVAL), "Rival gem"));
        put("item drill_broken/gem", either(on(BROKEN), "Broken gem"));
        put(
            "item drill_loose/gem",
            if second {
                "Loose gem, second cut"
            } else {
                either(on(LOOSE), "Loose gem")
            },
        );
        put("item drill_loose/spare", either(second, "Spare gem"));
        put(
            "item example/survey_core",
            either(on(EXAMPLE), "Survey core"),
        );
        for id in [ALPHA, BETA, LOOSE] {
            put(&format!("scenario {id}/run"), either(on(id), THERE));
        }
        for id in EXAMPLE_SCENARIOS {
            put(&format!("scenario {id}"), either(on(EXAMPLE), THERE));
        }
        put(
            "reinforced hull hp",
            if on(EXAMPLE) { "400" } else { "200" },
        );
        for key in [
            "example section",
            "example recipe",
            "example research",
            "metallurgy needs the example",
            "example station",
            "example track",
            "example role",
            "example encounter",
        ] {
            put(key, either(on(EXAMPLE), THERE));
        }
        let extra = self.on.len() + usize::from(second);
        put("items in all", &(self.base_items + extra).to_string());
        right
    }
}

const NONE: &str = "absent";
const THERE: &str = "there";

/// Every mod `id` needs, through others too.
fn needs(id: &str) -> BTreeSet<&'static str> {
    let mut all = BTreeSet::new();
    let mut open = vec![id.to_string()];
    while let Some(next) = open.pop() {
        for (own, direct) in OWN {
            if own == next {
                for need in direct {
                    if all.insert(*need) {
                        open.push(need.to_string());
                    }
                }
            }
        }
    }
    all
}

/// The same entries as the game has them.
fn the_content(world: &World) -> BTreeMap<String, String> {
    let there = |yes: bool| String::from(if yes { THERE } else { NONE });
    let mut is = BTreeMap::new();

    let items = world.resource::<GameItems>();
    for id in [
        "base/HullPlate",
        "drill_alpha/gem",
        "drill_beta/gem",
        "drill_gamma/gem",
        "drill_rival/gem",
        "drill_broken/gem",
        "drill_loose/gem",
        "drill_loose/spare",
        "example/survey_core",
    ] {
        let name = items
            .get(&ItemDesignId::from(id))
            .map(|item| item.name.clone());
        is.insert(format!("item {id}"), name.unwrap_or(NONE.to_string()));
    }
    is.insert("items in all".to_string(), items.iter().count().to_string());

    let scenarios = world.resource::<GameScenarios>();
    let runs = [ALPHA, BETA, LOOSE].map(|id| format!("{id}/run"));
    for id in runs.iter().map(String::as_str).chain(EXAMPLE_SCENARIOS) {
        is.insert(format!("scenario {id}"), there(scenarios.contains_key(id)));
    }

    let sections = world.resource::<GameSections>();
    let section = |id: &str| sections.0.iter().find(|section| section.base.id == id);
    is.insert(
        "reinforced hull hp".to_string(),
        section("base/reinforced_hull_section")
            .map_or(NONE.to_string(), |hull| format!("{:.0}", hull.base.health)),
    );
    is.insert(
        "example section".to_string(),
        there(section("example/plated_hull_section").is_some()),
    );
    is.insert(
        "example recipe".to_string(),
        there(
            world
                .resource::<GameRecipes>()
                .0
                .contains_key(&RecipeDesignId::from("example/survey_core")),
        ),
    );
    let tree = world.resource::<GameResearchTree>();
    let plated = ResearchNodeDesignId::from("example/plated_hulls");
    is.insert(
        "example research".to_string(),
        there(tree.contains(&plated)),
    );
    is.insert(
        "metallurgy needs the example".to_string(),
        there(
            tree.get(&ResearchNodeDesignId::from("base/t2_metallurgy"))
                .is_some_and(|node| node.needs.contains(&plated)),
        ),
    );
    is.insert(
        "example station".to_string(),
        there(
            world
                .resource::<GameStationDesigns>()
                .0
                .iter()
                .any(|station| station.id.to_string() == "example/outpost"),
        ),
    );
    is.insert(
        "example track".to_string(),
        there(
            world
                .resource::<GameMusicTracks>()
                .iter()
                .any(|track| track.id.0 == "example/hidden_nebula_cruise"),
        ),
    );
    is.insert(
        "example role".to_string(),
        there(
            world
                .resource::<GameStartRoles>()
                .0
                .iter()
                .any(|role| role.id.to_string() == "example/surveyor"),
        ),
    );
    is.insert(
        "example encounter".to_string(),
        there(
            world
                .resource::<GameEncounters>()
                .0
                .keys()
                .any(|id| id.as_str() == "example/survey_call"),
        ),
    );
    is
}

// ---- The screen ----

fn shown(world: &mut World, name: &str) -> bool {
    world
        .query::<(&Name, &InheritedVisibility)>()
        .iter(world)
        .any(|(called, seen)| called.as_str() == name && seen.get())
}

fn named(world: &mut World, name: &str) -> bool {
    world
        .query::<&Name>()
        .iter(world)
        .any(|called| called.as_str() == name)
}

/// The mod whose row holds `box_entity`.
fn mod_of_the_box(world: &World, box_entity: Entity) -> Option<String> {
    let row = world.get::<ChildOf>(box_entity)?.parent();
    let name = world.get::<Name>(row)?;
    name.as_str().strip_prefix("Mod Row: ").map(str::to_string)
}

/// Every box of the Mods screen with its state.
fn the_boxes(world: &World) -> Vec<(String, bool)> {
    world
        .iter_entities()
        .filter_map(|entity| {
            let checked = entity.get::<ThemedCheckbox>()?.0;
            Some((mod_of_the_box(world, entity.id())?, checked))
        })
        .collect()
}

/// Press the box on the row of `id`. Every box has one name, so the row tells
/// them apart.
fn press_the_box(world: &mut World, id: &str) -> bool {
    let boxes: Vec<Entity> = world
        .query_filtered::<(Entity, &InheritedVisibility), With<ThemedCheckbox>>()
        .iter(world)
        .filter(|(_, seen)| seen.get())
        .map(|(entity, _)| entity)
        .collect();
    let Some(entity) = boxes
        .into_iter()
        .find(|entity| mod_of_the_box(world, *entity).as_deref() == Some(id))
    else {
        return false;
    };
    world.trigger(Activate { entity });
    true
}
