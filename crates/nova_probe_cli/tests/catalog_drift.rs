//! Two display-free source gates over the example catalog, kept where the
//! catalog parser lives (`nova_probe_cli::load_example_catalog`) now that
//! `tests/examples_smoke.rs` is gone and probe is the only verdict on a run.
//!
//! Neither spawns anything: they read `Cargo.toml` and `examples/` off disk, so
//! they run everywhere, including a bare `cargo test` on a headless box.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// The repo root: this crate is `<root>/crates/nova_probe_cli`.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repo root must resolve from the crate manifest dir")
}

/// Disk and the `Cargo.toml` `[[example]]` catalog must agree exactly.
///
/// One direction is load-bearing and the rest is belt: with
/// `autoexamples = false`, an example file that has NO catalog block does not
/// build at all, and nothing else in the toolchain says so - it is silently
/// dead code. The other direction (a block with no file)
/// already fails the build, and the `examples/<category>/<file>` path shape is
/// pinned by `catalog::tests::refuses_an_uncategorized_path`; both are asserted
/// here anyway because the equality that catches the real case catches them
/// for free.
#[test]
fn catalog_matches_disk() {
    let root = repo_root();

    // Example roots on disk: every .rs file DIRECTLY under a category dir.
    // Deeper files (e.g. systems/system_turret_gunnery/slider.rs,
    // screenshots/shared/) are modules of a sibling root, data/ holds no
    // code, and examples/shared/ holds modules that examples of several
    // categories include by `#[path]`.
    let mut on_disk = BTreeSet::new();
    for category in std::fs::read_dir(root.join("examples")).unwrap() {
        let category = category.unwrap().path();
        if !category.is_dir() {
            panic!(
                "stray file directly under examples/ (examples live in \
                 category dirs): {}",
                category.display()
            );
        }
        if category.file_name().is_some_and(|name| name == "shared") {
            continue;
        }
        for entry in std::fs::read_dir(&category).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                let name = path.file_stem().unwrap().to_str().unwrap().to_string();
                let rel = path
                    .strip_prefix(&root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_string();
                on_disk.insert((name, rel));
            }
        }
    }

    // The catalog, via THE parser probe's multi-run specs resolve against -
    // one parser, two consumers, no drift between them. It refuses a manifest
    // without `autoexamples = false` itself, so this unwrap also pins that
    // discovery stays off.
    let catalog = nova_probe_cli::load_example_catalog(&root)
        .expect("the [[example]] catalog must parse (and autoexamples must stay off)");
    let cataloged: BTreeSet<(String, String)> = catalog
        .iter()
        .map(|example| (example.name.clone(), example.path.clone()))
        .collect();
    assert_eq!(
        cataloged, on_disk,
        "Cargo.toml [[example]] catalog and examples/ disagree - every \
         example file needs exactly one catalog block (and vice versa)"
    );
}

/// The systems/ invariant ROSTER: every invariant each range asserts, named.
///
/// Each entry is `(example, &[invariant slug, ...])`, and each slug must appear
/// in that example's source as a `nova_probe::probe_marker` literal
/// `"outcome: <slug>"` beside the `assert!` it belongs to.
///
/// EVERY `systems/` range is on it, not only the former section curriculum.
/// That is the doctrine made executable: a bug becomes a range here, the fix
/// turns it green, and the roster is what makes a later deletion of the
/// assertion fail a test rather than quietly pass.
///
/// Some slugs are ROUND-COMPLETION invariants - "the whole set held again on a
/// reloaded rig / in a second scene" - and have no assert of their own to sit
/// beside, because the fact they claim is that the round's OTHER asserts all
/// passed. Each rides the last assertion of its round (guarded on the round
/// label) rather than a step of its own, so it is still emitted only from a
/// line that a failing invariant would never reach:
///
/// - `damage invariants hold after reload` (system_hull_damage)
/// - `turret invariants hold after reload` (system_turret_gunnery)
/// - `launch chain holds in the crossing scene` (system_torpedo_launch)
///
/// The same reading covers a claim a STEP PREDICATE already held when the
/// reporting hook ran (`the live hull defends itself`, `the defeat overlay
/// comes up on death`): the hook is unreachable unless the predicate held, so
/// the marker still cannot be emitted by a run that failed the claim.
///
/// Three of `system_ship_editor`'s slugs are read the same way - `a floating
/// picker edits the colour of a scenario object`, `the Key row arms the rebind
/// and takes the key` and `the tree can be read as the ids an event names`.
/// Each sits in an `on_enter` hook that reports and logs, one beat after the
/// `until` that established it.
///
/// Five slugs are RECORDED OBSERVATIONS rather than claims - `the idle contact
/// cost is recorded` and `the settled step cost is recorded` (bug_sandbox_soak)
/// and `the swap cost is recorded` (bug_carve_apply) carry milliseconds, which
/// are a fact about the host that ran them and can never be asserted on a
/// shared runner. They are on the roster so the evidence cannot be deleted
/// quietly; each range's asserted claim beside them is structural.
///
/// `the replay digest is recorded` and `the entropy draw is recorded`
/// (system_headless_replay) read the same way for a different reason: the
/// claim that range carries is that TWO runs on one seed print one digest,
/// which a single process cannot see. The range prints; the runner diffs. The
/// slugs keep the printing on the roster.
///
/// The six `system_headless_*` ranges are `nova_channel` spikes rather than
/// probe ranges, and they landed without markers. They are held to the same
/// rule as everything else in `systems/`: whatever a range claims, it names.
///
/// What this test bounds is that every invariant is NAMED. That the invariants
/// HOLD is what the runs themselves prove, by panicking.
const SYSTEMS_ROSTER: &[(&str, &[&str])] = &[
    (
        "system_attitude_hold",
        &[
            "attitude command swept",
            "attitude tracks",
            "attitude reconverges after reload",
            "attitude ceiling is the hull structural limit",
            "attitude ignores mass at fixed geometry",
        ],
    ),
    (
        "system_turn_limit",
        &[
            "turn rate holds at the structural limit",
            "a shortened hull turns harder",
            "the intact hull is unmoved by its neighbour",
        ],
    ),
    (
        "system_hull_scaling",
        &[
            "the reference hulls span the size the sweep assumes",
            "both hulls publish a live attitude envelope",
            "the computer is pinned to the largest shipped hull",
            "a bigger hull is seen from further away",
            "the hull inputs are recorded",
            "a hull burns at the size of the hull",
        ],
    ),
    (
        "system_collision_damage",
        &[
            "two capitals may come alongside for free",
            "a touch under the safe speed is free at either hull size",
            "a ram spends hit points on both bodies",
            "the bite grows with the closing speed",
            "a ram on a rock is paid out of both durabilities",
            "a destructive ram leaves a wreck",
            "the contact census is recorded",
        ],
    ),
    (
        "system_ai_combat",
        &[
            "an engaged hull is flown by its flight computer",
            "an engaged hull holds its standoff instead of closing",
            "the engagement geometry is recorded",
        ],
    ),
    (
        "system_ai_evade",
        &[
            "a gun held on a hull breaks it into a weave",
            "a jink leg carries the whole hull off the line",
            "the weave is recorded",
        ],
    ),
    (
        "system_ai_patrol",
        &[
            "a hostile takes a flying patrol off its leg",
            "the patrol resumes on the route it kept",
            "the leash walks a dragged-out picket home",
            "the beat is recorded",
        ],
    ),
    (
        "system_gravity_wells",
        &[
            "a hull inside two wells is owned by one that reaches it",
            "the incumbent well holds until a challenger clears the margin",
            "the well crossing is recorded",
        ],
    ),
    (
        "system_flight_legs",
        &[
            "the composed leg chain completes on both hulls",
            "an unobstructed goto coasts before it brakes",
            "a replacement action owns the helm on the next flight tick",
            "the flown lanes are recorded",
        ],
    ),
    (
        "system_goto_detour",
        &[
            "a goto leg blocked by a rock is flown around it",
            "the hull never touches the rock",
            "the predicted path bends around the rock",
            "cancelling the goto drops the corner",
            "the detour flight is recorded",
        ],
    ),
    (
        "system_helm_orders",
        &[
            "a scenario order takes the helm and flies the hull",
            "a hostile contact takes the helm and leaves the order alone",
            "the cleared sky hands the same leg back",
            "the order log is recorded",
        ],
    ),
    (
        "system_thrust_and_plume",
        &[
            "burn accelerates",
            "plume material exists",
            "plume follows throttle",
            "partial throttle is proportional",
            "plume returns to idle",
        ],
    ),
    (
        "system_hull_damage",
        &[
            "partial hit exact",
            "section destroyed",
            "root and controller survive",
            "com follows surviving sections",
            "com moved aft",
            "root interpolates",
            "camera anchor tracks com",
            "damage invariants hold after reload",
        ],
    ),
    (
        "system_destruction_finale",
        &[
            "the turret breaks into its own art",
            "the thruster breaks into its own art",
            "the hull breaks into its own art",
            "ordinary carving leaves a viable asteroid",
            "the asteroid exhausts its own geometry",
            "one death leaves one body",
            "no death came apart into nothing",
        ],
    ),
    (
        "bug_carve_apply",
        &[
            "the cut severed bodies off the rock",
            "the swap takes one grid per rock",
            "the swap cost is recorded",
        ],
    ),
    (
        "system_turret_gunnery",
        &[
            "turret fired",
            "range target hit",
            "turret tracks the mover",
            "turret invariants hold after reload",
            "the fire gate is the size of what is shot at",
            "a folded mount has sunk behind shut lids",
            "the fold is lazier than the raise",
            "no round leaves a housed mount",
        ],
    ),
    (
        "system_wreck_lock",
        &[
            "an unrelated sever leaves the lock and the pin standing",
            "severing the pinned section clears the pin and keeps the lock",
            "the severed fragment is its own close contact",
            "a fragment is never acquired on its own",
            "the reticle and the inset follow the acquired fragment",
            "the same gun hits the fragment it acquired",
        ],
    ),
    (
        "system_mission_hud",
        &[
            "a posted objective reaches the stack in its own chip",
            "the marker chip stands off its target's projection",
            "the marker chip carries the live range to its target",
            "an off-screen mark pins to the edge and points home",
            "a comms cue reaches the panel in the speaker's own voice",
            "a bound readout renders its variable in the authored format",
            "a moved variable moves the readout with it",
            "the marker chip leaves with its target and the stack stands",
        ],
    ),
    (
        "system_interface_chip",
        &[
            "a fresh start shows the held chip with the interface key",
            "the first interface open takes the chip and its objective",
            "closing the interface does not bring the chip back",
        ],
    ),
    (
        "system_interface_head",
        &[
            "the head row shows every part in order",
            "the gain stands clear of the tabs and the balance",
        ],
    ),
    (
        "system_ship_audio",
        &[
            "a burst raking a hull collapses to one report per hull",
            "every hull's hit plays in the world, the player's own included",
            "a dead trigger clicks once a pull and not once a frame",
            "the drive's hum tracks the throttle and falls silent at rest",
        ],
    ),
    (
        "system_hud_scales",
        &[
            "every visible indicator lands on the live window",
            "the markers count one per section until the budget caps them",
            "the inset frames the capital's whole hull",
        ],
    ),
    (
        "system_torpedo_capital",
        &[
            "the fuze stands off the skin of both hull sizes",
            "the warhead stops on the face, not on the aim point",
            "the capital pays on the face the warhead reached",
            "a one-section hull is fuzed, not overflown",
        ],
    ),
    (
        "system_torpedo_launch",
        &[
            "the scene switch took the ordnance",
            "torpedo fired",
            "torpedo armed",
            "torpedo detonated",
            "torpedoes detonate before contact",
            "gate damaged",
            "launch chain holds in the crossing scene",
            "torpedo leads the crosser",
            "a warhead arms clear of the hull that fired it",
            "the ordnance makes its authored cruise",
        ],
    ),
    (
        "system_railgun_hulls",
        &[
            "one lance sits at the same station on both hulls",
            "recoil moves each hull by its own measured mass",
            "the off-axis shot spins the hull inside its own limits",
            "the computer takes the recoil back out of the heading",
            "the bore sight and the slug agree where the shot went",
        ],
    ),
    (
        "system_railgun_lance",
        &[
            "the commit outlives the trigger",
            "the charge bolt tracks the charge",
            "one slug rakes every layer",
            "recoil shoves the ship that fired",
            "the lance holds one shell",
            "the authored rake rides the shot",
            "the rake widens the corridor",
            "the rake spends one budget",
            "a wide rake craters instead of boring",
        ],
    ),
    (
        "system_blast_penetration",
        &[
            "destroyed section attenuates pressure",
            "surviving section stops pressure",
            "simultaneous blasts share one health snapshot",
            "fixtures do not consume penetration",
            "sections shield fixtures behind them",
        ],
    ),
    (
        "system_section_severing",
        &[
            "interior section becomes a hole",
            "detached component gets a rigid body",
            "command component keeps ship identity",
            "wreck remains inert and damageable",
            "a fragment leaves at the speed its own size asks for",
        ],
    ),
    (
        "system_docking_ports",
        &[
            "one command builds one connection and one root joint",
            "both sleeves reach out once the joint holds",
            "the sleeve never changes what the hull collides with",
            "the joint carries the pair without zeroing its drift",
            "the joint holds the pose the two hulls met in",
            "the hull off the helm ignores the throttle",
            "the neutral partner can drive the pair",
            "taking the helm drives the pair without breaking the joint",
            "relinquishing the helm restores neutral without undocking",
            "the dock verb takes the dock away from either hull",
            "the throttle bites the moment the dock lets go",
            "a destroyed port frees its partner",
            "the dock geometry is recorded",
            "the scenario hears every dock and every release",
        ],
    ),
    (
        "system_scenario_grammar",
        &[
            "onstart seeds variables and objectives",
            "the round arithmetic closes the round",
            "the trigger volume fires on enter and exit",
            "the disarmed escort fires the neutralized handler",
            "every kill reaches the tally",
            "a once handler retires after one pass",
            "both objectives complete",
        ],
    ),
    (
        "system_cinematic",
        &[
            "a live scene offers the skip on the real hud",
            "a paused scene refuses the skip",
            "the skip is announced before the finish",
            "an unskippable scene offers no way out",
            "a scene that runs out reports its finish",
            "the skip cancels the beats it did not play",
            "the title card comes down on its own",
        ],
    ),
    (
        "system_player_path",
        &[
            "the combat lock is on the prey",
            "the scenario saw the kill",
            "the scenario saw the travel lock",
            "the entity speed watch publishes a number",
        ],
    ),
    (
        "system_outcomes",
        &[
            "the defeat overlay comes up on death",
            "the retry reload clears the outcome",
            "the kill completes the objective",
            "the checkpoint queues the chain target",
            "the queued switch lingers",
            "continue loads the chained scenario",
        ],
    ),
    (
        "bug_neutralized_quiet",
        &[
            "the live hull defends itself",
            "the wreck holds no defence target",
            "the wreck still carries a working gun",
            "no mount is firing on a wreck",
            "a torpedo is inside the envelope",
            "the wreck still takes damage",
            "the wreck stays defeated once",
        ],
    ),
    (
        "system_borrowed_battery",
        &[
            "the computer claims an idle mount",
            "the cold hull fires inside the bearing gate",
            "the player lock steals every mount",
            "the mount returns only after the regrasp grace",
        ],
    ),
    (
        "system_ship_editor",
        &[
            "a blank ship is founded at its origin",
            "two clicks place two sections",
            "select mode selects, and places nothing",
            "Del removes the marked section",
            "the gallery lists the catalog",
            "the filter narrows the gallery",
            "the focus card names the part",
            "the gallery pick builds",
            "the build derives one connected graph",
            "hover and Q arm the part",
            "the skin clads the build",
            "the skin reflows around the held part",
            "the shared mount fits a hull face",
            "an occupied socket refuses",
            "a blocked drive lane refuses",
            "Add obeys the context",
            "Ctrl+S answers under the parts gallery",
            "an Add row opens the gallery on its kind",
            "a second ship stands beside the first",
            "an offset ship builds in its own space",
            "the scenario node lists both ships",
            "the palette places a world object",
            "the inspector writes a placed object's config",
            "a number under its floor is refused where it is typed",
            "one axis box writes one number",
            "the kind is picked from a list, not typed",
            "the picked kind is the rock on the stage",
            "Delete removes a world object",
            "a floating picker edits the colour of a scenario object",
            "pointing at a ship lights its row in the tree",
            "a world click selects the ship",
            "a drag slides the ship on the ground plane",
            "the Y handle moves the ship off the ground plane",
            "Frame Selection puts the camera on the marked node",
            "entering a node isolates it in the tree",
            "a tree row reveals its kind and its whole id on hover",
            "the Key row arms the rebind and takes the key",
            "the inspector opens on the fields the kind is authored through",
            "a tuned row keeps the part it names",
            "reset drops the field instead of pinning it",
            "the tree can be read as the ids an event names",
            "section ids survive exit and re-entry",
            "the scenario node reports the document",
            "the scenario root is authored like any other node",
            "the range's sky is picked from what the bundles ship",
            "a seeded hull is entered and inspected as a ship",
            "a named document saves without asking again",
            "New Scenario opens a blank scenario beside the open one",
            "the document survives a save and an open",
            "ids minted after a load do not collide",
            "the flown ship re-derives the graph",
            "the flown ship wears the skin",
            "a generated hull comes out bound",
        ],
    ),
    (
        "system_ui_scale",
        &[
            "a world-anchored label keeps its logical place",
            "the bar under-widgets measure ends where it did",
            "the stage's names stand apart",
            "the top bar keeps its controls apart",
        ],
    ),
    (
        "system_pause_settings",
        &[
            "the Settings panel fits a narrow window",
            "the Settings panel fits the smallest window the game allows",
            "the Settings panel stops at its own maximum width",
            "the window keeps a floor under its own layout",
            "a fresh install opens borderless",
            "an explicitly saved window mode survives a restart",
            "the menu's Settings panel fits a narrow window",
        ],
    ),
    (
        "system_field_controls",
        &[
            "a declared field wears its own unit",
            "a number is scrubbed by its own name",
            "a scrub arrives at the floor",
            "a vector axis is scrubbed by its row's step",
        ],
    ),
    (
        "system_input_modes",
        &[
            "insert mode keeps delete off the tree",
            "the keyboard comes back to normal",
            "browse mode keeps escape off the back-out",
            "bind mode keeps delete off the tree",
        ],
    ),
    (
        "bug_sandbox_soak",
        &[
            "every unshot rock collides as a hull",
            "the idle contact cost is recorded",
            "the settled step cost is recorded",
        ],
    ),
    (
        "system_hud_shell",
        &[
            "both shells enclose the live hull",
            "the flight chips clear the outer shell",
            "severing the hull shrinks its shells",
            "the shells stay nested through the shrink",
            "every camera mode clears the live hull",
            "the world-anchored chips clear their target",
        ],
    ),
    (
        "system_hud_indicators",
        &[
            "the lock is live under the sweep",
            "the focus meter fills during the dwell",
            "the dwell ring rides the dwell",
            "the reticle sits on the locked target",
            "the readout carries distance and health",
            "one component marker per section",
            "the target inset films the lock",
            "the safety is hot while combat-locked",
            "the destination marker tracks the goto",
            "the velocity sphere tracks the burn",
            "the pinned component marker is highlighted",
            "the stacked layouts measure the widget above them",
            "every indicator hides when its anchor dies",
        ],
    ),
    (
        "system_lock_line_of_sight",
        &[
            "a clear line takes the lock",
            "cover breaks a held lock",
            "cover keeps a lock from being taken",
            "a cleared line gives the lock back",
            "cover drops the travel designation too",
            "an engaged trip flies through the drop",
            "an idle lock does not time out",
        ],
    ),
    (
        "system_menu_boot",
        &[
            "F5 restarts the game onto the content on disk",
            "new game reaches gameplay",
            "the menu tore down",
        ],
    ),
    (
        "system_new_game_live_menu",
        &[
            "Next stands greyed while the typed seed is drawn",
            "the menu is gone once gameplay is up",
            "the world opens on the seed Create took",
        ],
    ),
    (
        "system_session_loop",
        &[
            "the launch scenario opens once and the menu is reachable",
            "leaving gameplay restarts the content exactly once",
            "the restart builds no throwaway menu or backdrop",
            "the restart leaves one status bar with its FPS and version",
            "a returned-to menu is a first-boot menu",
            "New Game after a restart starts the bundle's own start",
            "the session loop repeats at the same cost",
        ],
    ),
    (
        "bug_failed_assets",
        &[
            "a broken optional mod is disabled instead of blocking the boot",
            "the disabled set is persisted",
            "the mods that still work are untouched",
            "the acknowledgement re-enables nothing",
            "the recovered game still starts",
            "the native fatal report offers Quit",
            "the web fatal report explains instead of offering Quit",
        ],
    ),
    (
        "bug_menu_fallback",
        &[
            "the menu has no clean backdrop to draw",
            "the fallback camera is the menu's only 3D camera",
            "a bare menu ends the scenario it came from",
            "the fallback camera never stands over a live scene",
        ],
    ),
    (
        "system_scenario_picker",
        &[
            "the row click selects the row",
            "two or more rows measured",
            "the pane split holds across selections",
            "the played row is not the picker's default",
            "the picker starts the row the player clicked",
        ],
    ),
    (
        "bug_outcome_pause",
        &[
            "a scripted run is exempt from the focus pause",
            "losing the window pauses interactive play",
            "regaining the window never resumes by itself",
            "an outcome landing over the pause menu takes the screen",
            "a timed advance leaves no unpaused frame",
            "a timed advance hands its pause to the pause menu",
        ],
    ),
    (
        "bug_refused_scenario",
        &[
            "a refused scenario ends the one it replaces",
            "the refusal clears the scenario mirrors",
            "the refusal report names the issue",
            "the refusal leaves no loading panel over the report",
            "the refusal frees the cursor",
            "the refusal report reaches the main menu",
        ],
    ),
    (
        "system_interface",
        &[
            "tab opens the interface",
            "m switches the pane",
            "the modal covers a kept pane",
            "escape returns to the same pane",
            "nothing fires on the transition frames",
            "escape closes the interface",
        ],
    ),
    (
        "stress_bullets",
        &[
            "the battery assembled every mount",
            "a thousand rounds in the sky at once",
            "the volley drained to nothing",
            "the teardown left nothing behind",
        ],
    ),
    (
        "stress_torpedoes",
        &[
            "the rack assembled every bay",
            "a thousand torpedoes under guidance at once",
            "the ordnance drained to nothing",
            "the teardown left nothing behind",
        ],
    ),
    (
        "stress_point_defense",
        &[
            "both hulls stood up whole",
            "the computer took every mount",
            "the envelope filled with inbound ordnance",
            "the battery was working the stream",
            "the battery shot torpedoes down",
            "the sky filled with point-defense rounds",
            "the sky drained to nothing",
            "the teardown left nothing behind",
        ],
    ),
    (
        "stress_one_structure",
        &[
            "the hull assembled every section",
            "the structure aggregates to one body",
            "every section carries a health node",
            "the skin clad the whole hull",
            "the teardown left nothing behind",
        ],
    ),
    (
        "stress_many_structures",
        &[
            "the fleet assembled every ship",
            "every ship acquired a hostile",
            "the fleet comes back after a churn cycle",
            "the teardown left nothing behind",
        ],
    ),
    (
        "stress_hull_collapse",
        &[
            "one siege slug opens exactly its rake corridor",
            "every corridor cell left the hull",
            "every wreck piece went physical",
            "every piece is thrown clear of what buried it",
            "the chain of fires is the size of the collapse",
            "one hull coming apart is one kick",
            "the collapse frame cost is recorded",
            "the debris the collapse threw is recorded",
        ],
    ),
    (
        "system_headless_pointer",
        &[
            "the pause overlay lays out with no renderer",
            "a wire click resumes the game",
        ],
    ),
    (
        "system_command_shell",
        &[
            "a typed command answers from the live world",
            "Tab completes an id only the live world knows",
            "Escape gives back the surface the shell covered",
            "`;` opens the command shell over the Ship pane once the rebind is spent",
            "`;` opens the command shell from the pause menu",
            "the shell over the menu leaves the ambience running",
            "an armed Ship rebind takes `;` as its key and opens no shell",
            "an armed Ship rebind keeps the interface open under TAB",
            "an armed Ship rebind takes M as its key and keeps the pane",
            "the shell over flight keeps the game frozen",
            "the open computer sits above the modals it covers",
            "the shell gives back the pause menu it covered",
            "`;` opens the command shell on the main menu",
            "the open computer blocks the menu behind it",
            "the menu takes the click again once the computer closes",
        ],
    ),
    (
        "system_headless_replay",
        &[
            "the replay digest is recorded",
            "the entropy draw is recorded",
        ],
    ),
    (
        "system_headless_rebind",
        &[
            "the rebind run's settings store is inert",
            "the registry takes a wire rebind",
        ],
    ),
    (
        "system_headless_drag",
        &[
            "a wire drag moves the volume",
            "the slider widget agrees with the resource",
            "a wire drag moves the look sensitivity",
            "the flight rig reads the new mouse gain",
        ],
    ),
    (
        "system_settings_persist",
        &[
            "the run writes an isolated settings store",
            "the settings UI writes the store",
            "a new app comes up on the saved settings",
            "the rebound key drives the verb in gameplay",
            "the relaunched settings panel shows the saved values",
            "a reset clears the persisted keybind and nothing else",
            "an older partial store loads its omitted fields on defaults",
        ],
    ),
    (
        "system_training_journey",
        &[
            "the run writes an isolated training profile",
            "a fresh profile is offered Basic Training",
            "the corner opens the handbook on the first lesson",
            "opening a lesson reads it and proves nothing",
            "the handbook launches the lesson's own practice range",
            "a won range proves only the lessons that name it",
            "the proven record reaches the file",
            "a relaunch loads what the last run proved",
            "the loaded record reaches the screen",
            "reading the handbook does not answer the offer",
            "the dismissal is a setting and the record is not",
            "Lessons -> Basic Training loads the tutorial",
            "the answered offer is gone on the next launch",
            "the handbook is reachable without the corner",
            "a proven lesson can be practised again",
        ],
    ),
    (
        "system_headless_map_goto",
        &[
            "the press lands on the blip",
            "the window pointer reaches the blip",
            "the clicked blip engages GOTO on its contact",
        ],
    ),
    (
        "system_chapter_one",
        &[
            "the opening scene hands the helm back and posts the lane",
            "each mark comes down as the next one goes up",
            "the collar is staged inside the capture envelope",
            "the clamp completes the docking card and starts the transfer",
            "letting go and clamping again leaves no card behind",
            "every card posts and completes in the authored order",
            "the chapter ends in victory with the board clear and both hulls alive",
        ],
    ),
    (
        "system_world_sectors",
        &[
            "the free-play bootstrap authors no objects",
            "a sector is the same sector in any visit order",
            "invalid sector geometry refuses before materialization",
            "one cluster is one cluster from every sector that owns its bodies",
            "a sector's cluster and scatter counts add up to its manifest",
            "only a sector with no cluster body draws a background scatter",
            "every physical object stands clear inside its own sector",
            "arming the stream materializes the whole desired set",
            "every sector is requested and prepared before it is materialized",
            "a featured sector owns real planetoids and inert derelict ships",
            "crossing one boundary retains the shared slab and swaps a face",
            "the return trip leaves no duplicate root",
            "a destroyed streamed asteroid stays destroyed after its sector retires",
            "work for an undesired sector never materializes",
            "replacing the world config retires the world it built",
            "unloading the session removes every sector root",
        ],
    ),
    (
        "system_open_world",
        &[
            "new game opens the world setup modal without leaving the menu",
            "create starts the open world on the modal's seed",
            "the world arms on the session seed around the one player ship",
            "the open world spawns the picked start role's ship with its weapons bound",
            "the sectors around the player stream in",
            "each bound weapon fires from the player ship",
            "retry keeps the world seed",
            "every armed frame ran the observe stage",
            "no other scenario runs over an armed world or a sector root",
        ],
    ),
    (
        "system_world_resume",
        &[
            "the create phase injects carve, canister and credit fixture state directly through production APIs, disclosed as fixture state and not gameplay",
            "the create phase records the fixture's expected state",
            "the leave save keeps every live transient, in save-list order, with a kind tag and (for a round, a torpedo or a detached piece) its owner, pose and remaining lifetime",
            "the frame before the leave and the first frame after the Load are compared by a reported pixel-difference figure, never asserted",
            "the load phase resumes every piece of the saved fixture state",
            "a world folder with no world.ron lists refused and disabled",
            "every saved transient pairs with the thaw-time entry at the same save-list index, agreeing on kind and, for a round, a torpedo or a detached piece, owner, pose and remaining lifetime; the observer saw no duplicate entity (post-resume TempEntityState inserts, if any, are unrelated live gameplay, logged not asserted)",
            "the leave save carries the scenario state the fixture's own handlers authored: the spent once handlers, the variables, the objective, the running timer's remaining seconds and the generated mark",
            "the load phase resumes the saved scenario state: OnResume fired once and OnStart never, the spent once handlers stayed spent, and the objective, the variables, the timer's remaining seconds and the generated mark came back",
            "the resumed timer ends on its saved clock and its once handler completes the objective exactly once",
        ],
    ),
    (
        "system_start_roles",
        &[
            "create starts the picked start role",
            "the start role spawns its hull with its kit and its weapons bound",
            "the start hull passes the post-build checks",
            "the start hull docks at a generated station",
            "the start hull jettisons and takes an item back in",
            "the start role survives a save and a load",
            "load last save keeps the saved records",
            "every start role started",
            "every start role streams the same stations from one seed",
        ],
    ),
    (
        "system_open_world_identity",
        &[
            "the window streams one intact generated ship and one derelict",
            "a picked ship shows its name in the panel and only its code on the blip",
            "no map blip carries a generated ship's name",
        ],
    ),
    (
        "system_world_bounds",
        &[
            "the bounded range is a picker row the scenarios hand-off starts",
            "the fixed seed arms the world with no session around the one player ship",
            "the bounds block spawns one scenario area named bounds",
            "the sectors stream in around the bounded range",
            "leaving the bounds fires OnExit for the player exactly once",
            "the authored OnExit outcome shows",
            "the world stays armed and streamed past the edge",
        ],
    ),
    (
        "system_generated_marks",
        &[
            "the first survey contact is a generated body marked by payload binding",
            "the mark is remembered by the body's typed id",
            "the marked body's sector retires behind the player and takes the body",
            "the thawed body wears the same generated id and the remembered mark",
            "the remembered mark needs no second event",
        ],
    ),
    (
        "system_generated_stations",
        &[
            "the nearest generated station is found from the New Game spawn",
            "the reached station is a station body wearing its generated id and no address",
            "the station's sector retires behind the player and holds it as a station",
            "the thawed station wears the same generated id at the same pose",
        ],
    ),
    (
        "system_hold_events",
        &[
            "the berth lists one objective per hold event and none fires at load",
            "a Buy fires OnTraded once with the trader as subject",
            "a trade fires OnCreditsChanged once per party with the signed delta",
            "a Ship pane repair fires OnRepaired once naming the section code and the plates",
            "a jettison fires OnJettisoned once per stack when the intake drops the canister",
            "a canister the intake takes fires OnPickedUp once per stack",
            "a paying mining pulse fires OnMined once naming the rock and the miner",
            "each hold event completes its authored objective and the tour ends in Victory",
        ],
    ),
    (
        "system_station_body",
        &[
            "station spawns from content",
            "station stands and is seen",
            "station holds its attitude",
            "station freezes as a station",
            "station thaws whole",
            "station rides back onto its post",
        ],
    ),
    (
        "system_station_docking",
        &[
            "a living station holds the helm",
            "a dead station hands the helm to the player",
            "an enemy station refuses docking on the HUD",
        ],
    ),
    (
        "system_station_rebuild",
        &[
            "a lost section is rebuilt at a station",
            "a rebuilt section survives a freeze and thaw",
        ],
    ),
    (
        "system_station_swap",
        &[
            "a cross-family swap is refused",
            "a section is swapped at a station",
            "a swapped section survives a freeze and thaw",
            "a tab switch closes the catalogue and its camera",
        ],
    ),
    (
        "system_station_swap_intake",
        &[
            "a generated station offers the wide intake as a swap",
            "an intake swap keeps the hold",
        ],
    ),
    (
        "system_contraband_trade",
        &[
            "a lawful station docks a hull that carries contraband",
            "a lawful station's market refuses a contraband sale",
            "a station that is not lawful buys contraband at its bid",
        ],
    ),
    (
        "system_station_add",
        &[
            "an add at an occupied point is refused",
            "a section is added to a base hull",
            "a base hull's added section survives a freeze and thaw",
            "a section is added to a generated hull",
            "a generated hull's added section survives a freeze and thaw",
        ],
    ),
    (
        "system_station_restock",
        &[
            "a thawed station restocks by the play time it stood frozen",
            "a loaded world restocks the station from the saved clock",
        ],
    ),
    (
        "system_civilization_stance",
        &[
            "three neutralized hulls turn their civilization enemy and its station refuses docking",
            "the rival neighbour warms to ally and its station hires out escorts",
            "the stances survive a save and a load and a remote civilization is untouched",
            "an enemy by events decays to neutral and the station admits again",
        ],
    ),
    (
        "system_civilization_fights",
        &[
            "two ships of hostile civilizations target each other",
            "a hit lands between the hostile pair",
            "the friendly and the neutral pairs hold their fire",
            "the civilization fight is recorded",
        ],
    ),
    (
        "system_pirate_raids",
        &[
            "the pirate's goal opens at no raid",
            "a neutral trader the player neutralizes counts one raid",
            "an enemy raider with no market counts one raid",
            "a friendly ship counts one raid and meets the step",
            "the raids are recorded",
        ],
    ),
    (
        "system_sos_docked_station",
        &[
            "a rescue at a station with a ship docked docks the player at the kept port",
            "the rescue leaves the docked ship and the player undamaged",
        ],
    ),
    (
        "system_station_buy",
        &[
            "a station holds its hulls for sale at sale spots",
            "a buy adds the hull to the fleet and the player stays in its ship",
            "a switch at the station hands the player the docked fleet ship",
            "the retired record holds the parked hulls",
            "the thawed station parks the same hulls",
            "a switch hands the player the parked old ship back for free",
            "the leave save holds the player's hull and the parked hulls",
            "a loaded world gives back the player's hull and the parked hulls",
        ],
    ),
    (
        "system_station_trade_dock",
        &[
            "an empty trader takes a dock order home",
            "a trader docked home loads the surplus its market buys",
            "the trade dock is recorded",
        ],
    ),
    (
        "system_station_trade_trip",
        &[
            "a loaded trader takes a dock order at its market",
            "a trader sells its cargo at the market",
            "a trader hands the sale price in at home",
            "the trade trip is recorded",
        ],
    ),
    (
        "system_station_ledger_fee",
        &[
            "a short balance holds the trader docked at home",
            "a transfer from afar starts the run and pays one fee",
            "the started run pays its fee once",
        ],
    ),
    (
        "system_station_ledger_keep",
        &[
            "an owned station's trader buys the KEEP shortfall at its market",
            "the KEEP buy reaches the owned station",
        ],
    ),
    (
        "system_station_workers",
        &[
            "a hire takes a worker into the fleet for one shift's fee",
            "a repeat hire pays its next shift",
            "a hire ends with its shift and the worker goes back on offer",
            "a buy takes a worker into the fleet as the player's own ship",
            "a bought station hands its workers over",
        ],
    ),
    (
        "system_ships_stations",
        &[
            "the stations list pins the docked station and lists the owned stations",
            "a remote owned station takes a typed transfer and refuses one it cannot pay",
            "a remote owned station takes recipe edits",
            "an owned escort holds and follows from the Ships pane",
            "an assign puts an owned ship on a roster for its fee",
            "a bought docked station turns into its books in place",
            "undocked the stations list leads with the owned stations",
        ],
    ),
    (
        "system_station_hire",
        &[
            "the station hires out its workers",
            "an escort is hired from a station's workers",
            "hired escorts spawn where their workers stood, clear of every hull",
            "an escort crosses sectors beside the player",
            "escorts follow a start from rest on their own drive",
            "an escort flies formation through a turn",
            "the leave save holds the escort in the player's fleet",
            "a loaded escort is beside the player and follows",
            "a killed escort is gone from the fleet after a save and a Load",
        ],
    ),
    (
        "system_station_own",
        &[
            "an unowned station is its civilization's",
            "a station is bought from its civilization",
            "the chart holds the bought station as the player's",
            "a bought station stays the player's across a retire and a thaw",
            "the leave save holds the station owned",
            "a loaded station is still the player's",
            "the Map's chart view shows the station as the player's",
        ],
    ),
    (
        "system_station_strip",
        &[
            "an undock stops a whole-ship strip and keeps what it took",
            "a part-stripped wreck stays part-stripped across a retire and a thaw",
            "a whole-ship strip runs with the HUD closed and removes the docking port last",
            "a finished strip demolishes the wreck and releases the player",
            "a finished strip's yield is in the hold",
            "a wreck a strip demolished stays gone across a retire",
            "a living station shows the Stations tab and refuses a strip",
        ],
    ),
    (
        "system_station_round_trip",
        &[
            "the lost section is rebuilt from its recipe at a generated station",
            "the retired cell's record holds the station as left",
            "the thawed station is the station as left",
            "the leave save holds the station as left",
            "a loaded world gives back the station and the rebuilt section",
        ],
    ),
    (
        "system_sandbox_station",
        &[
            "a marked hull with no port reads as no station",
            "Play refuses a hull the station lint refuses",
            "a marked hull with a port and a controller reads ready",
            "the marked hull spawns as a station",
            "the sandbox station holds still with no thrust",
            "the sandbox station levels",
            "the sandbox station admits a dock",
        ],
    ),
    (
        "system_station_storage",
        &[
            "the docked player buys and sells at a living station",
            "the player stores parts in the station's storage",
            "the retired station's record holds its storage",
            "the thawed station gives back the same stacks",
            "a store past the cap refuses on the form",
            "the leave save holds the station's storage",
            "a loaded world gives the station its storage back",
        ],
    ),
    (
        "system_ship_consumables",
        &[
            "a repair kit heals over time",
            "a kit with nothing to repair is refused",
        ],
    ),
    (
        "system_ship_craft",
        &[
            "a ship recipe crafts in flight",
            "a station recipe refuses undocked",
        ],
    ),
    (
        "system_world_chart",
        &[
            "a docked station's summary reaches the chart",
            "the player starts docked at the allied starting station",
            "the chart's objectives list what the player has to do",
            "the Jobs pane shows the goal's steps in flight",
            "the chart records the three entered cells",
            "the map's chart view reads the station by its code",
            "the discovery log lists the station",
            "the leave save holds the chart and the start",
            "a loaded world restores the chart",
        ],
    ),
    (
        "system_station_jobs",
        &[
            "a docked station posts a seeded board",
            "an accept holds the job",
            "the chart view marks the held job",
            "the leave save holds the job",
            "a loaded world restores the job and the board",
            "a passed window renews the unheld offers and pins the held job",
            "a thaw renews only the unheld offers",
            "a hand-in pays the reward and completes the job",
            "a hand-in renews the slot under a new posting",
        ],
    ),
    (
        "system_station_visits",
        &[
            "a profiled ship binds a visit to a living station",
            "a docked visit's receipt conserves credits and goods",
            "a docked visit posts its jobs under visit ids",
            "a visit ends with its ship released",
            "pending visits stay within the living stations",
            "a docked player accepts a visit job from the board",
        ],
    ),
    (
        "system_role_goals",
        &[
            "the charter opens standing with its steps at zero",
            "three neutralize hand-ins ready goal step 1",
            "the goal step 1 hand-in pays 3,000 cr in flight",
            "buying a station readies goal step 2",
            "the goal step 2 hand-in meets the charter",
            "the map's chart view shows the charter met",
            "the leave save keeps both paid steps",
            "a load restores both paid steps",
        ],
    ),
    (
        "system_scenario_jobs",
        &[
            "the scenario walk accepts a recover job",
            "the scenario walk reads the hand-in refused until done",
            "the scenario walk sees the recover job done",
            "the scenario walk is paid the reward and the scenario grants",
            "a scenario counts the steps of a job in order",
            "a scenario posts a job that is accepted and handed in under its key",
            "a scenario taking more than the hold carries is refused",
            "a scenario sets the stance of a docked station's civilization",
        ],
    ),
    (
        "system_job_recover",
        &[
            "a recover job is posted and accepted",
            "the hand-in is refused until the recover job is done",
            "the world marks the recover job done",
            "the hand-in pays the recover job",
        ],
    ),
    (
        "system_job_escort",
        &[
            "a escort job is posted and accepted",
            "the hand-in is refused until the escort job is done",
            "the escort's hauler waits for the rendezvous",
            "the hauler leaves when the escort arrives",
            "the raiders spring with the escort in formation",
            "the escorted hauler survives the ambush to its mark",
            "the world marks the escort job done",
            "the hand-in pays the escort job",
        ],
    ),
    (
        "system_job_ammo_economics",
        &[
            "a escort job is posted and accepted",
            "the hand-in is refused until the escort job is done",
            "the escort's hauler waits for the rendezvous",
            "the hauler leaves when the escort arrives",
            "the raiders spring with the escort in formation",
            "the escorted hauler survives the ambush to its mark",
            "the world marks the escort job done",
            "the hand-in pays the escort job",
        ],
    ),
    (
        "system_job_distress",
        &[
            "a distress job is posted and accepted",
            "the hand-in is refused until the distress job is done",
            "the world marks the distress job done",
            "the hand-in pays the distress job",
        ],
    ),
    (
        "system_encounters",
        &[
            "eligible travel fires the drawn encounter",
            "the hail job is accepted in space",
            "the dock with the caller pays the hail job",
            "the encounter command fires a named encounter",
            "a standing offer and its caller come back on Load",
        ],
    ),
    (
        "system_job_supply",
        &[
            "a supply job is posted and accepted",
            "the hand-in is refused until the supply job is done",
            "a dock with the hold short leaves the supply job open",
            "the world marks the supply job done",
            "the hand-in pays the supply job",
        ],
    ),
    (
        "system_job_neutralize",
        &[
            "a neutralize job is posted and accepted",
            "the hand-in is refused until the neutralize job is done",
            "the world marks the neutralize job done",
            "the hand-in pays the neutralize job",
        ],
    ),
    (
        "system_station_orbit",
        &[
            "station rides its orbit",
            "station takes a hit",
            "station levels after a hit under gravity",
            "station holds its orbit",
        ],
    ),
    (
        "system_catalogue_keys",
        &[
            "the catalogue keys are named",
            "tab opens and the wheel pages the catalogue",
            "tab returns to the catalogue as it was left",
            "escape steps back one layer per press",
            "tab elsewhere closes only the interface",
        ],
    ),
];

/// How many invariants the `systems/` ranges assert between them.
const SYSTEMS_INVARIANTS: usize = 707;

/// Every `systems/` range names EXACTLY the invariants on its roster.
///
/// The stopping rule made executable: "deepen" is bounded by a named invariant
/// list per run, so the list has to live somewhere
/// a deletion fails. Dropping an invariant leaves the run green - probe's
/// `invariants_held` counts VIOLATIONS, and a range that asserts less simply
/// violates nothing - and this test is what turns that into a red one. The runs
/// themselves are what prove the invariants HOLD; this only pins WHICH.
///
/// Matched both ways on purpose: a roster slug with no marker is an invariant
/// that was removed, and a marker with no roster slug is one added without
/// saying so. The example set is read from the catalog rather than a second
/// hand-kept list, so a new `systems/` range needs a roster to pass.
#[test]
fn systems_ranges_assert_their_invariant_roster() {
    const PREFIX: &str = "\"outcome: ";

    let root = repo_root();
    let listed: usize = SYSTEMS_ROSTER.iter().map(|(_, names)| names.len()).sum();
    assert_eq!(
        listed, SYSTEMS_INVARIANTS,
        "the systems/ roster lists {listed} invariants, not {SYSTEMS_INVARIANTS}"
    );

    let catalog = nova_probe_cli::load_example_catalog(&root).expect("the catalog must parse");
    let ranges: BTreeSet<&str> = catalog
        .iter()
        .filter(|example| example.category == "systems")
        .map(|example| example.name.as_str())
        .collect();
    assert_eq!(
        SYSTEMS_ROSTER
            .iter()
            .map(|(example, _)| *example)
            .collect::<BTreeSet<_>>(),
        ranges,
        "every systems/ example needs a roster, and only those"
    );

    for (example, names) in SYSTEMS_ROSTER {
        let path = root.join("examples/systems").join(format!("{example}.rs"));
        let source = std::fs::read_to_string(&path).unwrap();
        let marked: BTreeSet<&str> = source
            .match_indices(PREFIX)
            .filter_map(|(at, _)| {
                let rest = &source[at + PREFIX.len()..];
                rest.find('"').map(|end| &rest[..end])
            })
            .collect();
        assert_eq!(
            marked,
            names.iter().copied().collect::<BTreeSet<_>>(),
            "{example} does not emit exactly its roster of invariant markers; \
             each invariant carries one `nova_probe::probe_marker` named \
             `outcome: <slug>` beside its assert"
        );
    }
}
