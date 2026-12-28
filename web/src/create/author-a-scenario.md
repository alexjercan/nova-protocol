# Create your first scenario

This tutorial shows how to create a small shooting-range scenario in `.nova`. You start with the working Example Mod, follow one objective from start to victory, edit the scenario, and play it in the game without changing game code.

This page covers the steps needed for a first scenario. Use the [modding reference](../reference/) to look up all events, filters, actions, objects, and expression nodes.

You can also build a scenario visually in the Mod Editor without writing `.nova` text. Select **Sandbox** on the main menu to open the Mod Hub and create a mod; its first scenario opens in the editor. In **SCENE**, place objects and edit their fields in the Inspector. In **EVENTS**, drag handler, sequence, filter, action, and value blocks from the palette onto the canvas—block shapes show which slots accept each type, only handler blocks stand alone on the canvas, and clicking `...` opens all fields of a block. Drop a block onto the palette to delete it. **Problems** lists any empty required slots and blocks Play and Save until filled. Use **Assets** to add more scenarios. Save writes a mod under an `editor_`-prefixed ID based on the mod name; use **Import** before editing a hand-authored mod. See [The Mod Editor](../mod-editor/) for panels, shortcuts, and import details.

<a id="1-start-with-the-working-example"></a>
## 1. Open Example Mod

The repository includes a playable starter at `assets/mods/example/`. Its shooting range already has lights, a player ship, and two asteroid targets. This tutorial focuses on the scenario handlers.

From the repository root, confirm that the starter is valid:

```sh
nix develop --command cargo run content lint --target example
```

The three files in the mod are:

```text
assets/mods/example/
|- example.bundle.nova    # lists the mod's content and resources
|- example.nova           # sections, items, scenarios: the gameplay
`- example.content.nova   # the art and sound the .nova sections need
```

Open `example.nova` and find `scenario example/arena`, which defines the shooting range used below.

<a id="2-understand-the-scenario-file"></a>
## 2. Read the scenario declaration

A `.nova` file holds declarations. Each scenario is one `scenario` block:

```nova
scenario example/arena {
  name = "Example Arena"
  description = "Destroy two drifting rocks under a mod-shipped skybox."
  cubemap = "self://textures/nebula.png"
  world = void(interface = [map, hull, inventory])
  // The mission handlers go here, as `on` blocks.
}
```

The example uses these scenario fields:

- `example/arena` is the ID: the mod namespace followed by a stable name used by the game and other scenarios.
- `name` and `description` appear in the Scenarios menu.
- `cubemap` sets the background skybox image.
- `world` selects the world type (here, an empty void where handlers spawn all objects) and which interface tabs appear.
- Each `on` block defines an event handler.

See [Scenario files](../scenarios/) for the complete field table, including thumbnails and menu backdrops.

<a id="3-plan-one-short-story"></a>
## 3. Plan the scenario

Plan the opening message, the objective, and the victory condition before writing `.nova`:

1. Setup: Range Control welcomes the player.
2. Objective: Destroy two asteroid targets.
3. Victory: Complete the HUD objective and show the victory screen.

Use the HUD objective to tell the player what to do, and a short story message to provide context. Test the playable flow before adding more dialogue.

The finished scenario follows this path:

```mermaid
flowchart TD
    Start["OnStart: spawn scene, set destroyed = 0, add objective"] --> Play
    Play["Player destroys a target"] --> Destroyed["OnDestroyed: target filter passes"]
    Destroyed --> Count["VariableSet: destroyed += 1"]
    Count --> Check{"OnUpdate: destroyed > 1 and arena_done == 0?"}
    Check -->|no| Play
    Check -->|yes| Finish["Mark done, complete objective, show Victory"]
```

## 4. Events, filters, and actions

Put these mission handlers inside the `scenario` block. Top-level `world` blocks are for session-seeded generated worlds.

A handler has three parts:

- The event specifies when to check (such as `OnStart` or `OnDestroyed`).
- Every `filter` line must pass.
- The actions run in order.

Add `once <id>` to run a handler only the first time its filters pass. The ID is a unique local name within the scenario, and saves record completed `once` handlers by that ID. See [`once`](../scenarios/#once---a-beat-that-happens-one-time).

This handler reacts only when the first target is destroyed:

```nova
on OnDestroyed once target_one_down {
  filter entity(id = "example_target_1")
  variable_set(
    key = "destroyed",
    expression = add(factor(name("destroyed")), term(factor(literal(number(1))))),
  )
}
```

When `OnDestroyed` reports `example_target_1`, this handler adds 1 to `destroyed`.

The example includes a matching handler for `example_target_2`. Separate filters ensure unrelated asteroids do not count.

See [Events](../events/), [Filters](../filters/), and [Actions](../actions/) for all available constructs.

## 5. Start the objective

`OnStart` runs once when the scenario loads. The example uses it to spawn the scene, initialize variables, and add a HUD objective:

```nova
variable_set(key = "destroyed", expression = term(factor(literal(number(0)))))
variable_set(key = "arena_done", expression = term(factor(literal(number(0)))))
objective(
  id = "clear_range",
  text = "Destroy the two derelict rocks. Aim with the mouse, [Left Mouse] fires.",
)
```

This introduces two common actions:

- `variable_set` stores mission state.
- `objective` adds a goal to the HUD.

Initialize variables before any filter reads them. See [Variables and expressions](../expressions/) for the full expression grammar.

## 6. Finish the objective

The `OnUpdate` victory handler checks the counter each frame and runs once after both asteroid targets are destroyed:

```nova
on OnUpdate once range_cleared {
  filter expression(greater_than(term(factor(name("destroyed"))), term(factor(literal(number(1))))))
  variable_set(key = "arena_done", expression = term(factor(literal(number(1)))))
  objective_complete(id = "clear_range")
  outcome(kind = victory, message = "Range cleared. Nice shooting.")
}
```

The filter passes when `destroyed > 1`. The `once` ID prevents `OnUpdate` from showing victory again. `arena_done` is kept as a variable because timed hint handlers in `example.nova` read it so they stop showing hints after the player finishes.

The remaining actions complete the HUD objective and show the victory screen.

<a id="7-make-it-yours"></a>
## 7. Edit the scenario

Edit `example/arena` before adding new mechanics:

1. Change the scenario `name` and `description`.
2. Change the `narrative_cue` speaker and text in `OnStart`.
3. Change the `objective` text.
4. Change the names, positions, or radii of the two asteroid targets. Asteroid durability grows with the cube of its radius, so adjust it in small steps; see [asteroid radius and durability](../objects/#sizing-a-rock-you-want-shot).
5. Change the `outcome` message.

For example:

```nova
narrative_cue(
  speaker = "Harbor Master",
  text = "Two wrecks block the lane. Clear them before the convoy arrives.",
)
```

If you add a third required asteroid target, add its `OnDestroyed` handler and change the victory check from `destroyed > 1` to `destroyed > 2`.

After testing this scenario, browse the [Actions reference](../actions/) for objective markers, beacons, dialogue, enemy ships, and scenario transitions.

<a id="8-load-and-play-it"></a>
## 8. Load and play the scenario

The Example Mod is listed in `assets/mods.catalog.nova`. Run these steps from the repository root:

1. Check the mod:

```sh
nix develop --command cargo run content lint --target example
```

2. Start the game:

```sh
nix develop --command cargo run --features dev
```

3. In the main menu, open **Mods**.
4. Select **Example Mod** and enable it.
5. Return to the main menu and open **Scenarios**.
6. Select your renamed scenario and press **Play**.
7. Destroy both targets and confirm that the objective completes and the Victory screen appears.
8. Stop the game, edit `example.nova`, and repeat the two commands.

<div class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Image needed</span>
        <span class="figure__placeholder-name">assets/wiki-first-scenario-picker.png</span>
        <span class="figure__placeholder-note">The Scenarios menu with the enabled Example Mod scenario selected and its Play button visible.</span>
    </div>
    <figcaption class="figure__caption">Enable the mod first, then launch its visible scenario from the Scenarios menu.</figcaption>
</div>

Once the scenario works, give your mod its own folder and ID using [Mod files](../mod-files/), then follow [Publish a mod](../publish-a-mod/) to share it. It appears in the Scenarios menu automatically because its role is [`chapter`](../scenarios/#roles) (backdrops and lessons are not listed there).

<a id="9-common-mistakes"></a>
## 9. Common mistakes

- Check every `.nova` call, argument, and field name; an unknown name prevents the file from loading.
- Write an optional value as the bare value, or omit it.
- Initialize every variable before a filter reads it.
- Spawn an object before an action targets its ID.
- Add lights to every visible scene (copy the light setup from Example Mod).
- Use unique IDs for scenarios, objectives, objects, and variables.

For syntax and field details, see the [modding reference](../reference/).
