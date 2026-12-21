# Create your first scenario

This tutorial builds a small shooting-range scenario in `.nova`. You will start
with the working Example Mod, follow one objective from start to victory, make
it your own, and run it in the game. No code changes are required.

This page teaches one happy path. Use the
[modding reference](../reference/) when you need the complete list of events,
filters, actions, objects, and expression nodes.

There is a second way in. **Sandbox**, on the main menu, opens the Mod Hub.
Create a mod there, and its first scenario opens in the editor. SCENE and
EVENTS are two MODES of it: SCENE lays out the range beside the Inspector, and
EVENTS draws the same script this page writes by hand as blocks that fit
together. Drag a block off the palette and every place it fits lights up. A
handler is a cap with a stack of actions under it, a sequence wraps its steps,
a filter is a six-sided block, and a value is a round one, so the shape tells
you what goes where. Fill a value on its block, and a block's `...` chip opens a
pop-up with every field. A handler alone stands on the bare canvas, and dropping a
block on the palette deletes it. An empty socket is a Problem, and it stops
Play and Save until you fill it. The Assets tab adds more scenarios to the same
mod. Save writes an ordinary mod under an `editor_`-prefixed id
derived from its name. The editor opens and overwrites nothing without that
prefix, so a hand-authored mod like the one below stays out of its reach until
you import it. See [The Mod Editor](../mod-editor/) for the panels, the keys and
what an import keeps. Read on for what the blocks mean either way.

## 1. Start with the working example

The repository includes a playable starter at `assets/mods/example/`. It
already contains the long but routine scene setup: lights, a player ship, and
two asteroid targets. This tutorial focuses on the mission script around that
setup.

From the repository root, first confirm that the starter is valid:

```sh
nix develop --command cargo run content lint --target example
```

The two files you will use are:

```text
assets/mods/example/
|- example.bundle.ron    # lists the mod's content and resources
|- example.nova          # sections, items, scenarios: the gameplay
`- example.content.ron   # the art and sound the .nova sections need
```

Open `example.nova` and find `scenario example/arena`. That declaration is
the shooting range used below.

## 2. Understand the scenario file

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

For this tutorial, each field has one job:

- `example/arena` is the id: the mod namespace, then the stable name used by
  the game and other scenarios.
- `name` and `description` appear in the Scenarios menu.
- `cubemap` sets the background image.
- `world` says the scene is only what the handlers spawn, and which interface
  tabs it shows.
- The `on` blocks hold the mission logic.

The complete field table, including thumbnails and menu backdrops, is in
[Scenario files](../scenarios/).

## 3. Plan one short story

Keep a first scenario small. Write three beats before you write `.nova`:

1. Setup: Range Control welcomes the player.
2. Goal: Destroy two derelict rocks.
3. Payoff: Complete the objective and show victory.

One line of story text per beat is enough. Objectives tell the player what to
do. Story messages provide voice and context. Add more dialogue only after the
playable flow works.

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

Write the handlers in this walkthrough inside the `scenario` block. `world`
blocks are for session-seeded generated worlds, not mission setup.

A handler has three parts:

- The event says when to check, such as `OnStart` or `OnDestroyed`.
- Every filter must pass.
- The actions then run in order.

A handler can also say `once <id>`, which retires it the first time its
filters pass. The id is a local name, unique in the scenario. The save
records the spent handler by that id. See
[`once`](../scenarios/#once---a-beat-that-happens-one-time).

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

Read it as: "When an object is destroyed, continue only if it is
`example_target_1`, then add one to `destroyed`."

The example has a matching handler for `example_target_2`. Separate filters
make sure unrelated asteroids do not count.

See [Events](../events/), [Filters](../filters/), and [Actions](../actions/)
for every available construct.

## 5. Start the objective

`OnStart` runs once when the scenario loads. The example uses it to spawn the
scene and initialize the mission. Near the end of its action list, it sets the
counter and adds a HUD objective:

```nova
variable_set(key = "destroyed", expression = term(factor(literal(number(0)))))
variable_set(key = "arena_done", expression = term(factor(literal(number(0)))))
objective(
  id = "clear_range",
  text = "Destroy the two derelict rocks. Aim with the mouse, [Left Mouse] fires.",
)
```

This introduces two useful actions:

- `variable_set` stores mission state.
- `objective` adds a goal to the HUD.

Variables must be initialized before a filter reads them. The full expression
grammar is in [Variables and expressions](../expressions/).

## 6. Finish the objective

The victory handler checks the counter every frame. It runs only after both
rocks are gone and only once:

```nova
on OnUpdate once range_cleared {
  filter expression(greater_than(term(factor(name("destroyed"))), term(factor(literal(number(1))))))
  variable_set(key = "arena_done", expression = term(factor(literal(number(1)))))
  objective_complete(id = "clear_range")
  outcome(kind = victory, message = "Range cleared. Nice shooting.")
}
```

`destroyed > 1` means two or more targets are gone. `once` is what
stops this repeating `OnUpdate` event from showing victory again: the handler
retires the moment the count gate passes. `arena_done` stays a variable
because the TIMED beats below read it - they must not nag a player who has
already finished.

The remaining actions complete the HUD objective and show the victory screen.
This is enough for a complete first scenario.

## 7. Make it yours

Edit the existing `example/arena` before adding new mechanics:

1. Change the scenario `name` and `description`.
2. Change the `narrative_cue` speaker and text in `OnStart`.
3. Change the `objective` text.
4. Change the two asteroid names, positions, or radii. A rock's radius is its
   durability and it is cubic, so raise it in small steps - see [sizing a rock
   you want shot](../objects/#sizing-a-rock-you-want-shot).
5. Change the `outcome` message.

For example:

```nova
narrative_cue(
  speaker = "Harbor Master",
  text = "Two wrecks block the lane. Clear them before the convoy arrives.",
)
```

Keep the setup, goal, and payoff connected. If you add a third required
target, add its `OnDestroyed` handler and change the win check from
`destroyed > 1` to `destroyed > 2`.

Do not try to learn every action here. Useful next steps include markers,
beacons, dialogue, enemy ships, and scenario transitions. Browse them in the
[Actions reference](../actions/) after this version runs.

## 8. Load and play it

The Example Mod is already listed in `assets/mods.catalog.ron`. Use this exact
iteration loop from the repository root.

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
7. Destroy both targets. Confirm that the objective completes and the Victory
   screen appears.
8. Stop the game, edit `example.nova`, and repeat the two commands.

<div class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Image needed</span>
        <span class="figure__placeholder-name">assets/wiki-first-scenario-picker.png</span>
        <span class="figure__placeholder-note">The Scenarios menu with the enabled Example Mod scenario selected and its Play button visible.</span>
    </div>
    <figcaption class="figure__caption">Enable the mod first, then launch its visible scenario from the Scenarios menu.</figcaption>
</div>

When the scenario works, give it its own folder and id with
[Mod files](../mod-files/), then follow [Publish a mod](../publish-a-mod/) to
make it installable by other players. It appears in the Scenarios menu on its
own, because it is a [`chapter`](../scenarios/#roles); a backdrop or a practice
range is left out.

## 9. Common mistakes

- `.nova` is strict. A misspelled call, argument or field stops the file from
  loading.
- Write an optional value as the bare value, or leave it out.
- Initialize a variable before a filter reads it.
- Spawn an object before an action targets its id.
- Give every visible scene lights. Copy the light setup from the Example Mod.
- Use unique ids for scenarios, objectives, objects, and variables.

For syntax and field details, use the [modding reference](../reference/).
