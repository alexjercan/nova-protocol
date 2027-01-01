# Actions

This page lists all 70 actions that a handler can use. When all filters of a handler pass, its actions run in the order in which you wrote them. In a `.nova` file, an action has the form
`name(field = value, ...)`. The tables show the type name of each action, such as `ObjectiveComplete`. Write it in snake case, such as `objective_complete`. If an action fails, for example because an id does not exist, the game writes a warning to the log and continues with the next action.

| action | group | description |
|---|---|---|
| [`SpawnScenarioObject`](#spawnscenarioobject) | [world](#spawning-the-world) | spawn one object: an anchor, asteroid, planet, ship, station, beacon or light |
| [`SpawnStartRole`](#spawnstartrole) | [world](#spawning-the-world) | spawn the player's ship for the start role that the player selected in New Game |
| [`ScatterObjects`](#scatterobjects) | [world](#spawning-the-world) | spawn `count` copies of an object at random positions. The same seed gives the same positions |
| [`SpawnCanister`](#spawncanister) | [world](#spawning-the-world) | spawn one loose cargo canister with items |
| [`DespawnScenarioObject`](#despawnscenarioobject) | [world](#spawning-the-world) | remove an object with all its parts |
| [`DestroyShip`](#destroyship) | [world](#spawning-the-world) | destroy a ship with the normal destruction effects |
| [`CreateScenarioArea`](#createscenarioarea) | [world](#spawning-the-world) | create an invisible sphere that fires `OnEnter` and `OnExit` |
| [`Objective`](#objective) | [mission](#mission-story) | add an objective to the Comms tab and show it one time in the HUD, or update its text |
| [`ObjectiveComplete`](#objectivecomplete) | [mission](#mission-story) | complete an objective |
| [`ObjectiveMarkerAttach`](#objectivemarkerattach) | [mission](#mission-story) | show the gold objective marker on an object |
| [`ObjectiveMarkerDetach`](#objectivemarkerdetach) | [mission](#mission-story) | remove the objective marker from an object |
| [`NarrativeCue`](#narrativecue) | [mission](#mission-story) | show one line of dialogue in the dialogue box. The line can give an objective |
| [`EndTalk`](#endtalk) | [mission](#mission-story) | remove the lines of dialogue that still wait |
| [`HudReadout`](#hudreadout) | [mission](#mission-story) | show the value of a variable in the HUD |
| [`SetRibbonKeys`](#setribbonkeys) | [mission](#mission-story) | show selected controls or hide the keybind ribbon |
| [`HintEmphasisSet`](#hintemphasisset) | [mission](#mission-story) | highlight one key of the keybind ribbon in gold |
| [`HintEmphasisClear`](#hintemphasisclear) | [mission](#mission-story) | remove the gold highlight from a key |
| [`PlaySound`](#playsound) | [sound](#sound) | play one sound in the interface or at an object |
| [`PlayMusic`](#playmusic) | [sound](#sound) | play a music track of the scenario in place of the normal music |
| [`StopMusic`](#stopmusic) | [sound](#sound) | stop the music track of the scenario |
| [`Sequence`](#sequence) | [pacing](#pacing) | run a list of steps. Each step can wait for a time or an event |
| [`Cinematic`](#cinematic) | [pacing](#pacing) | run a list of steps as a cinematic, which the player can skip if you allow it |
| [`PickOne`](#pickone) | [pacing](#pacing) | run one action from a list, picked at random |
| [`CancelCinematic`](#cancelcinematic) | [pacing](#pacing) | end a cinematic that is running |
| [`CinematicTitle`](#cinematictitle) | [pacing](#pacing) | show a title with a place, a date and one line of text |
| [`ScreenEffect`](#screeneffect) | [pacing](#pacing) | show an effect over the whole screen, such as a red alert |
| [`ClearScreenEffect`](#clearscreeneffect) | [pacing](#pacing) | end the effect over the screen, and its sound |
| [`Outcome`](#outcome) | [flow](#flow-outcomes-transitions) | show the VICTORY or DEFEAT screen and stop the game |
| [`NextScenario`](#nextscenario) | [flow](#flow-outcomes-transitions) | start another scenario |
| [`BackdropDone`](#backdropdone) | [flow](#flow-outcomes-transitions) | report that a menu background scenario is finished. The menu then shows the next one |
| [`SetShipCapabilityStop`](#ship-capabilities) | [ship state](#ship-state) | enable or disable STOP on a ship |
| [`SetShipCapabilityGoto`](#ship-capabilities) | [ship state](#ship-state) | enable or disable GOTO on a ship |
| [`SetShipCapabilityOrbit`](#ship-capabilities) | [ship state](#ship-state) | enable or disable ORBIT on a ship |
| [`SetShipCapabilityLock`](#ship-capabilities) | [ship state](#ship-state) | enable or disable the radar LOCK on a ship |
| [`SetShipCapabilityRcs`](#ship-capabilities) | [ship state](#ship-state) | enable or disable RCS on a ship |
| [`SetShipCapabilityPointDefense`](#ship-capabilities) | [ship state](#ship-state) | enable or disable point defense on a ship. With point defense, the turrets shoot at torpedoes automatically |
| [`SetAllegiance`](#setallegiance) | [ship state](#ship-state) | change the allegiance of a ship |
| [`MoveShipTo`](#moveshipto) | [ship state](#ship-state) | fly a ship to a position |
| [`ForceAlign`](#forcealign) | [ship state](#ship-state) | turn a ship toward a position and hold this direction |
| [`StopShip`](#stopship) | [ship state](#ship-state) | stop a ship with the STOP maneuver |
| [`PatrolShip`](#patrolship) | [ship state](#ship-state) | fly a ship one time along a list of waypoints and back to the start |
| [`OrbitShip`](#orbitship) | [ship state](#ship-state) | put a ship into a stable orbit around a gravity well |
| [`ClearShipOrder`](#clearshiporder) | [ship state](#ship-state) | cancel the helm order of a ship |
| [`ZeroShipMotion`](#zeroshipmotion) | [ship state](#ship-state) | set the speed and the rotation of a ship to zero immediately. This also works for the player's ship |
| [`ShipScan`](#shipscan) | [ship state](#ship-state) | send scan pulses out from a ship, which mark the hulls that they reach |
| [`ForceRailgunFire`](#forcerailgunfire) | [ship state](#ship-state) | fire one railgun of a ship |
| [`ForceTorpedoFire`](#forcetorpedofire) | [ship state](#ship-state) | launch a torpedo from one torpedo bay at a target |
| [`SetInfiniteAmmo`](#setinfiniteammo) | [ship state](#ship-state) | enable or disable unlimited ammunition for all weapons of a ship |
| [`RefillAmmo`](#refillammo) | [ship state](#ship-state) | fill the magazines of all weapons of a ship, or of one weapon |
| [`SetAILeash`](#setaileash) | [ship state](#ship-state) | limit the fight of an AI ship to a sphere, or remove this limit |
| [`SetAIEngageRange`](#setaiengagerange) | [ship state](#ship-state) | set the distance at which an AI ship detects enemies, or restore the default |
| [`SetAIPointDefenseRange`](#setaipointdefenserange) | [ship state](#ship-state) | set the distance at which the turrets of an AI ship shoot at torpedoes, or restore the default |
| [`GrantCredits`](#grantcredits) | [ship state](#ship-state) | give credits to a ship or a station, or take credits from it |
| [`GiveItems`](#giveitems) | [ship state](#ship-state) | add items to the cargo of a ship or a station |
| [`TakeItems`](#takeitems) | [ship state](#ship-state) | remove items from the cargo of a ship or a station |
| [`PostJob`](#postjob) | [ship state](#ship-state) | post a delivery job on the job board of a generated station |
| [`SetRelation`](#setrelation) | [ship state](#ship-state) | set the relation of a civilization with the player |
| [`SetStationPriceMultiplier`](#setstationpricemultiplier) | [ship state](#ship-state) | change the prices a living station offers the player |
| [`GrantResearch`](#grantresearch) | [ship state](#ship-state) | finish a research node for the player, with all nodes that it needs |
| [`VariableSet`](#variableset) | [variables](#variables-timers-debugging) | calculate an expression and store the result in a variable |
| [`TimerStart`](#timerstart) | [variables](#variables-timers-debugging) | start or restart a scenario timer |
| [`TimerCancel`](#timercancel) | [variables](#variables-timers-debugging) | cancel a scenario timer |
| [`DebugMessage`](#debugmessage) | [variables](#variables-timers-debugging) | write a line to the log in debug builds |
| [`SetCamera`](#setcamera) | [camera](#camera-photo-mode) | set the camera to a fixed position and direction |
| [`SetCameraAnchor`](#setcameraanchor) | [camera](#camera-photo-mode) | attach the camera to an object and select what it looks at |
| [`ReleaseCamera`](#releasecamera) | [camera](#camera-photo-mode) | return the camera to the player's ship |
| [`SuspendPlayerControl`](#suspendplayercontrol) | [camera](#camera-photo-mode) | disable the controls of the player |
| [`ResumePlayerControl`](#resumeplayercontrol) | [camera](#camera-photo-mode) | enable the controls of the player again |
| [`Screenshot`](#screenshot) | [camera](#camera-photo-mode) | save an image of the game window as a PNG file |
| [`SetSkybox`](#setskybox) | [camera](#camera-photo-mode) | change the skybox while the scenario runs |

**Ids in actions.** An action finds an id only among the objects that the scenario spawned. A ship action accepts only the id of a complete ship. The id of a section, such as `"controller"`, does not work there, because many ships can have a section with this id. Spawn an
object before you use its id. If the object does not exist, the action does nothing and the game writes a warning to the log.

<a id="spawning-the-world"></a>
## Actions for objects

### SpawnScenarioObject

Spawns one object. `base` contains its id, name, position and rotation. `kind` sets the type of the object and its fields. See [Scenario objects](../objects/) for the seven kinds.

```nova
spawn_scenario_object(
  base = { id = "rock_1", name = "Rock", position = (100, 0, -400), rotation = (0, 0, 0, 1) },
  kind = asteroid(
    design = "base/rock",
    radius = 50,
    initial_velocity = (0, 0, 0),
    texture = "dep://base/textures/asteroid.png",
    kind = "rock",
  ),
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `base` | object base | required | the id, name, position and rotation (see below) |
| `kind` | object kind | required | `anchor(..)`, `asteroid(..)`, `planet(..)`, `spaceship(..)`, `station(..)`, `beacon(..)` or `light(..)` |

Fields of `base`:

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the object. Events, filters and actions use it |
| `name` | string | required | the name that the player sees |
| `position` | 3-tuple | required | the position in the world in meters |
| `rotation` | 4-tuple | required | the rotation as a quaternion `(x, y, z, w)` |

Lint reports an error if one handler spawns the same id twice, and a warning if two handlers spawn the same id. The ids `@player` and `@lock` are also errors. In the terminal, they mean the ship that the player controls and the target of its travel lock.

</details>

**Spawn a wreck with loot.** A wreck is a ship without a controller and with `lootable = true`. It spawns as a derelict, and only its hull sections and docking ports work. When the player docks with it, the player has the helm of both ships. The player can take its items and credits and can use
Strip or Refurbish.

```nova
spawn_scenario_object(
  base = {
    id = "wreck_1",
    name = "Gutted Freighter",
    position = (400, 0, -900),
    rotation = (0, 0, 0, 1),
  },
  kind = spaceship(
    design = prototype(id = "base/freighter_derelict"),
    controller = none,
    initial_velocity = (0, 0, 0),
    allegiance = neutral,
    inventory = { "base/HullPlate" = 4, "base/Frame" = 2 },
    lootable = true,
    credits = 250,
  ),
)
```

The fields are the same as for a [`Spaceship`](../objects/#spaceship) object. The items must fit in the cargo of the ship.

### SpawnStartRole

Spawns the player's ship for the [start role](../start-roles/) that the player selected in New Game. The ship has the design, the credits and the items of the role. The game sets the controls for each kind of section:

- PDC turrets: the left mouse button, or the right trigger on a gamepad.
- Railguns: <kbd>R</kbd>, or the View button.
- Torpedo bays: <kbd>F</kbd>, or the left bumper.
- Mining beams: <kbd>V</kbd>, <kbd>B</kbd>, <kbd>N</kbd>, and <kbd>C</kbd> in order. The first mining beam also uses the right trigger on a gamepad.

The name of the ship is the name of its design.

```nova
spawn_start_role(())
```

<details class="explain">
<summary>Show explanation</summary>

The action has no fields. The game generates the id of the ship in a New Game and keeps it after a Switch and a Load. After a Load, the action spawns the ship that the player controlled at the save. You do not know this id, so use the id from an event, such as `$other_id`. In an
`OnDestroyed` handler, use the field `controlled`.

You cannot set the position. The ship spawns next to the start station and docks there when the station has loaded. The start station is the nearest station of a civilization that is an Ally at the start. New Game does not accept a seed without such a station near the center of the world.

You can use this action only in a scenario with `world = generated(seed = none)`. In all other scenarios, lint reports an error. The action counts as the player spawn of the scenario. If the game was not started with New Game, or if the role does not exist, the action writes an
error to the log and spawns nothing. After a Load, the game applies the saved state to the ship, docked or undocked.

</details>

### ScatterObjects

Spawns `count` copies of an object at random positions, for example for an asteroid field. The same seed always gives the same positions. The first copy has the id `"{id_prefix}0"`, the second `"{id_prefix}1"`, and so on.

```nova
scatter_objects(
  id_prefix = "asteroid_",
  count = 20,
  seed = 433757350076153856,
  region = box(min = (-1000, -200, -1000), max = (1000, 200, 1000)),
  template = {
    base = { id = "asteroid_", name = "Asteroid", position = (0, 0, 0), rotation = (0, 0, 0, 1) },
    kind = asteroid(
      design = "base/rock",
      radius = 10,
      initial_velocity = (0, 0, 0),
      texture = "dep://base/textures/asteroid.png",
      kind = "rock",
    ),
  },
  asteroid_radius = (10, 30),
  asteroid_designs = [
    ("base/rock", "rock", 12),
    ("base/carbon", "carbon", 4),
    ("base/ice", "ice", 3),
    ("base/metal", "metal", 1),
  ],
  min_separation = 320,
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id_prefix` | string | required | the start of the ids of all copies. Lint accepts an id in a filter that starts with this prefix |
| `count` | integer | required | the number of copies. The game spawns at most 4096. Lint reports an error for a much higher number |
| `seed` | integer | required | the seed for the random positions. The same seed gives the same positions at each load. If the asteroid in `template` has no `seed`, the game also calculates the shape of each asteroid from this seed |
| `region` | region | required | the area for the copies, in meters (see below) |
| `template` | object config | required | the object to copy. It can be of each kind and has the same `base` and `kind` as in `SpawnScenarioObject` |
| `asteroid_radius` | (minimum, maximum) | none | only for asteroids: a random radius for each asteroid, in meters. The maximum is not included |
| `asteroid_designs` | list of (design, kind, weight) | required for asteroids | the `.nova` asteroids of the field, the [kind](../objects/#what-a-rock-is-made-of) of each one, and its weight. A higher weight makes an asteroid more common. For example, with the weights 12 for `base/rock` and 1 for `base/metal`, about one of 13 asteroids is metal. Omit the field for other objects |
| `min_separation` | number | none | the minimum distance in meters between the centers of two copies. The game always keeps the copies apart, also without this field (see below). It includes the copies of earlier `ScatterObjects` actions. The game tries 64 positions for each copy. If no position is free, it does not spawn this copy |

Forms of `region`:

| form | fields | description |
|---|---|---|
| `box(min = (..), max = (..))` | both required | random positions in a box |
| `ring(center = (..), inner = .., outer = .., y_min = .., y_max = ..)` | all required | random positions in a horizontal ring, with a distance from the center between `inner` and `outer` and a height between `y_min` and `y_max` |

If you add an asteroid to `asteroid_designs`, the positions and sizes of the field do not change. Lint reports an error, and the action spawns nothing, if a field of asteroids has no `asteroid_designs` or only weights of 0. It is also an error if no `.nova` file contains the asteroid, or if the
kind is not the kind of the asteroid.

The copies do not overlap. For each copy, the game uses its real size. An asteroid can extend up to six times its `radius` from its center, and a planet has its surface radius. The game compares only the copies of `ScatterObjects` actions. It does not check a planet from
`SpawnScenarioObject`.

If the asteroids start without a velocity, put the complete field outside the sphere of influence of each planet, and add the size of the largest asteroid. If you do not do this, an asteroid can spawn inside the planet or fall toward it. Lint cannot find this problem.

Use `min_separation` for a larger distance, for example so that a ship can fly through the field. The game uses the larger one of two values: `min_separation`, or the sum of the two sizes. A small value has no effect.

The game selects the random radius before it looks for a position, so the number of tries does not change the sizes. The graphics quality does not change the number of asteroids.

</details>

### SpawnCanister

Spawns one cargo canister that does not move. A ship collects it with a cargo intake, like a canister of mined ore.

```nova
spawn_canister(item = "base/IronOre", count = 10, position = (0.0, 40.0, -200.0))
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `item` | item id | required | the id of the [item](../objects/#inventory) |
| `count` | whole number | required | the number of items in the canister. It must be 1 or more |
| `position` | position | required | the position in meters |

The canister has no id, so other actions cannot use it. [`OnPickedUp`](../events/#hold-events) fires when a ship collects it. Lint reports an error, and the scenario does not load, for a `count` of 0, for an unknown item, and for items that weigh
more than 1,000 kg together.

</details>

### DespawnScenarioObject

Removes the object with this id and all its parts. For example, remove a beacon when the player has reached it.

```nova
despawn_scenario_object(id = "beacon_1")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the object. If it does not exist, the game writes a warning to the log |

If the object is inside a trigger area, `OnExit` does not fire for it.

</details>

### DestroyShip

<!-- crates/nova_scenario/src/actions/spawn.rs `DestroyShipActionConfig`;
     world form: crates/nova_lang/src/compile.rs `damaged_ship_targets`. -->

Destroys the ship with this id in the same way as damage: the ship breaks apart with the normal effects. To remove a ship without effects, use [`DespawnScenarioObject`](#despawnscenarioobject).

```nova
destroy_ship(id = "raider_1")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the ship. If it does not exist or is the id of a station, the action does nothing and the game writes a warning to the log |

You can also use this action in a [world rule](../items-recipes-rules/#rules-that-run-scenario-actions). In a world rule for `OnDamage`, the `id` must be the ship from the filter.

</details>

### CreateScenarioArea

Creates an invisible sphere. It fires [`OnEnter`](../events/#onenter) and [`OnExit`](../events/#onexit) with its id.

```nova
create_scenario_area(
  id = "safe_zone",
  name = "Safe Zone",
  position = (0, 0, -1000),
  rotation = (0, 0, 0, 1),
  radius = 100,
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the area in `OnEnter` and `OnExit` |
| `name` | string | required | the name of the area |
| `position` | 3-tuple | required | the center of the sphere in meters |
| `rotation` | 4-tuple | required | the rotation. It has no effect on a sphere |
| `radius` | number | required | the radius of the sphere in meters |

You can create the area at each time in the scenario. If an object is already inside the new area, `OnEnter` fires for it.

A beacon with `area_radius` has its own area, so it does not need this action.

</details>

<a id="mission-story"></a>
## Actions for objectives, dialogue and the HUD

### Objective

Adds an objective to the Comms tab. The HUD shows it one time, in gold, at the bottom of the screen. If a character says the objective, use the `objective` field of [`NarrativeCue`](#narrativecue) in place of this action.

```nova
objective(id = "destroy_asteroids", text = "Objective: Destroy 5 asteroids!")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the objective. `ObjectiveComplete` uses it |
| `message` | string | required | the text of the objective. In a `.nova` file, this field is `text`. It can hold [key tokens](#keys-in-a-message) |

If you use the same id with a new text, the text of the objective changes. You can use this for a count, such as "recovered 1/3". If you use the same id with the same text, the game writes a warning to the log.

</details>

### ObjectiveComplete

Completes the objective with this id. It moves to **Completed** in the Comms tab.

```nova
objective_complete(id = "destroy_asteroids")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the objective. If no `Objective` or `NarrativeCue` action in this scenario gives the id, lint reports an error and the scenario does not load |

</details>

### ObjectiveMarkerAttach

Shows a gold marker with the current distance, and a label if you give one, on an object.

```nova
objective_marker_attach(target_id = "beacon_1", label = "BEACON 1")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `target_id` | string | required | the id of the object. Spawn the object first. You can also use `$id` or `$other_id` for the objects of the event |
| `label` | string | required | a short text, such as "BEACON 1". With `""`, the marker shows only the distance |
| `next` | bool | `false` | `true` marks the target after the current one: a small, empty diamond without text |

For a path of many beacons, give the beacons an empty label. Mark the beacon to fly to, and mark the one after it with `next = true`. The player then sees where the path goes, without more text.

If you use the action again for the same object, the label changes. If the object is removed, its marker is also removed.

Use `$id` or `$other_id` for an object from the generator, such as an asteroid or a derelict. The game generates its id while it runs, so lint reports an error if you write the id. The game stores the marker by body id, restores it when the sector unloads and reloads, and saves it for Load.

</details>

### ObjectiveMarkerDetach

Removes the objective marker from an object.

```nova
objective_marker_detach(target_id = "beacon_1")
```

<details class="explain">
<summary>Show explanation</summary>

You can use `$id` and `$other_id` as in `ObjectiveMarkerAttach`. For a generated object, this also works while its sector is not loaded.

| field | type | default | description |
|---|---|---|---|
| `target_id` | string | required | the id of the object. If the object does not exist, the action does nothing and the game writes no warning |

</details>

### NarrativeCue

Shows one line of dialogue in the HUD, with the portrait and the name of the speaker. The dialogue box is above the keybind ribbon. It shows one line at a time, with automatic reading time between 4 and 30 seconds depending on the length of the text. Later lines queue in order. The player can press `Enter` (or their message-next key) to go to the next line.

```nova
narrative_cue(speaker = "Foreman Okono", text = "Strip it clean, Kestrel.", dwell = 12s)
narrative_cue(speaker = "Copilot", text = "You heard the man.", hint = "Hold {key:fire} to cut.")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `speaker` | string | required | the name of the speaker. The game shows it in capital letters |
| `text` | string | required | the text of the line |
| `hint` | string | none | how to do it, and with which keys. The box shows it in a darker strip below the line. It comes and goes with the line. If you omit it, there is no strip |
| `dwell` | duration | none | the time for which the line is visible, such as `12s`. The game uses at least 3 s and at most 30 s, and lint reports a warning for other values. If you omit it, the number of words sets the time |
| `icon` | asset path | none | the portrait of the speaker, such as `"self://icons/okono.png"`. If you omit it, the box shows the first letter of the name |
| `objective` | string | none | the id of the objective that the line gives. Put its words between `{goal}` and `{/goal}` in `text` |

<h4 id="keys-in-a-message">Keys in a message</h4>

Do not write the name of a key, because the player can change the controls. Write a token into the text. The game shows the icon of the current key in its place. The icon changes when the player changes the key or uses another device.

| token | what the game shows |
|---|---|
| `{key:free_look}` | the key of this action. For `fire`, `torpedo`, `railgun` and `mine`, it is the key of the section on the player's ship |
| `{look}` | the word `mouse`, or `stick` if the player uses a gamepad |
| `{goal}..{/goal}` | the words between the two tokens, in gold with a diamond before them. Only in the `text` of a line with an `objective` |

```nova
narrative_cue(speaker = "Chief Adler", text = "Hold {key:free_look} and move the {look}.")
```

You can use the key tokens in the text and the hint of a line, an objective, the Comms log and the lesson screen. Lint reports an error for an unknown action.

<h4 id="objective-in-a-message">An objective in a message</h4>

```nova
narrative_cue(
  speaker = "WICK",
  text = "You have control. {goal}Leave the asteroid belt.{/goal}",
  objective = "leave",
)
```

The words in gold are the objective. The Comms tab lists them until an [`ObjectiveComplete`](#objectivecomplete) uses the id. Lint reports an error for an `objective` without gold words, and for gold words without an `objective`.

The objective says what to do. Put the keys that do it in the `hint`, such as `"Press {key:autopilot_stop} to stop."`. Lint reports an error for an objective in a hint, and a warning for an empty hint.

**Set the time between two lines.** A new line waits until the previous line is finished. If a sequence posts lines too fast, the dialogue is later than the other actions of the sequence. Wait for the reading time of the previous line: 2.2 s plus 0.38 s for each word of its text and its hint, at least 4 s and at most 30 s.

Use more time if the player is flying. Write only one idea in each line.

The game deletes the Comms log at the end of the scenario.

Lint reports a warning if one handler has two lines of dialogue. It also reports a warning if a handler has a line of dialogue and a Defeat [`Outcome`](#outcome), because the outcome screen covers the line. Use the `message` of the outcome for the last text.

</details>

### EndTalk

Removes the lines that still wait for the dialogue box, because the player already did what they talk about.

```nova
end_talk(())
```

<details class="explain">
<summary>Show explanation</summary>

The action has no fields. The line on the screen stays for its time, and the Comms log keeps all lines. [`ObjectiveComplete`](#objectivecomplete) also removes the waiting lines, so you do not need both.

</details>

### HudReadout

Shows the current value of a scenario variable in the HUD, such as a time, a score or a countdown.

```nova
hud_readout(
  slot = "run_timer",
  variable = "scenario_elapsed",
  format = time,
  label = "TIME",
  visible = true,
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `slot` | string | required | the id of the readout. You can show several readouts at the same time. Use the same id again to change or remove a readout |
| `variable` | string | required | the variable, such as `"scenario_elapsed"`. If it does not exist or is not a number, the readout shows 0.0 |
| `format` | format | `number` | `number` (one decimal), `integer` (rounded) or `time` (`mm:ss.s`) |
| `label` | string | none | the text before the value, such as `"TIME"` |
| `visible` | bool | `true` | `true` shows or updates the readout. `false` removes it |

Use the action one time. The readout then always shows the current value of the variable. The value does not change while the game is paused or the outcome screen is visible, so the final time of a race stays visible. The game removes the readout at the end of the scenario.

</details>

### SetRibbonKeys

Replace the scenario's current keybind ribbon list. Pass an empty list to hide
it. The list stays in effect until the next `SetRibbonKeys` or the end of the
scenario. A new attempt starts with the scenario's original `keys` list, and a
save keeps the list active when it was made.

```nova
set_ribbon_keys(keys = ["RCS", "DOCK"])
set_ribbon_keys(keys = [])
```

| Field | Type | Default | Meaning |
| --- | --- | --- | --- |
| `keys` | list of strings | required | distinct names from the [key row](../scenarios/#key-row) |

### HintEmphasisSet

Highlights one key of the keybind ribbon in gold. A tutorial can use it to show the player a key.

```nova
hint_emphasis_set(verb = "RADAR")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `verb` | string | required | one of `"DRIVE"` (the key THRUST), `"STOP"`, `"GOTO"`, `"ORBIT"`, `"CANCEL"`, `"RADAR"`, `"RCS"`, `"DOCK"` or `"HELM"`. For another value, the action does nothing and the game writes a warning to the log |

A command that the player cannot use yet is dark in the keybind ribbon. The highlight also works for such a command, but it does not enable the command. To enable it, use a [`SetShipCapability*`](#ship-capabilities) action.

</details>

### HintEmphasisClear

Removes the gold highlight from a key. The game also removes all highlights at the end of the scenario.

```nova
hint_emphasis_clear(verb = "RADAR")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `verb` | string | required | the key, with the same names as in `HintEmphasisSet` |

</details>

<a id="sound"></a>
## Sound and music

### PlaySound

Plays one sound. Use it for a sound that no object makes. The sounds of objects, such as a cargo intake or an explosion, are fields of these objects.

```nova
play_sound(sound = "self://sounds/warn_lock.wav", category = alarm, at = ui)
play_sound(sound = "self://sounds/hatch.wav", category = machinery, at = body("$id"))
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `sound` | asset path | required | the sound file |
| `category` | sound category | required | the category of the sound. It sets the volume and the range |
| `at` | `ui` \| `body(id)` | required | the place of the sound. `body` needs the id of a scenario object, `$id` or `$other_id` |

The action has no volume. The game plays all sound files with the same loudness, and the category sets the volume. See [How sounds play](../sections/#how-sounds-play).

Use `ui` for the interface categories: `ui_click`, `ui_tick`, `ui_confirm`, `ui_error`, `notice`, `objective`, `comms`, `alarm`, `cockpit`, `cockpit_tick`, `scan`, `editor` and `preview`. These sounds have no position. Use `body` for the categories of the world, such as `explosion`, `impact`, `machinery` and `pickup`. These
sounds play at the position of the object.

Lint reports an error, and the scenario does not load, if a category does not fit the value of `at`, if the category is for repeated sounds (such as `drive`), or if it is `music`. If the object does not exist, the game refuses the action with the reason `unknown_body`.

</details>

### PlayMusic

Plays a music track of the scenario, for example for a boss fight. It takes over from the [scenario music policy](../scenarios/#scenario-music). When the track ends or `StopMusic` stops it, the playlist, silence or normal music returns.

```nova
play_music(sound = "self://music/boss.ogg", fade_in = 2, then = loop, in_combat = keep)
play_music(
  sound = "dep://base/music/unseen.ogg",
  fade_in = 4,
  then = resume,
  in_combat = yield,
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `sound` | asset path | required | the music track, an `.ogg` file |
| `fade_in` | seconds | required | the time in which the current music changes to this track. It must be `0.0` or more |
| `then` | `resume` \| `loop` | required | what happens at the end of the track. With `resume`, the scenario music policy returns. Normal music waits its usual pause. With `loop`, the track plays again |
| `in_combat` | `yield` \| `keep` | required | what happens in a fight. With `yield`, the combat music replaces the track, and the track does not return. With `keep`, the track continues |

A music track must be an OGG Vorbis file. For other files, lint reports an error and shows the command that converts the file:

```
ffmpeg -i song.wav -c:a libvorbis -q:a 4 song.ogg
```

Lint reports an error if `fade_in` is negative or not a number. A menu background scenario (`role = backdrop`) cannot use `PlayMusic` or `StopMusic`, because the menu has its own music. A second `PlayMusic` replaces the first track and uses its own `fade_in`.

</details>

### StopMusic

Stops the track started by `PlayMusic` and returns to the scenario music policy. If there is no `PlayMusic` track, an active scenario playlist keeps playing. In normal music, the current track fades out and the next track starts after the usual pause.

```nova
stop_music(fade_out = 3)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `fade_out` | seconds | required | the time in which the music becomes silent. It must be `0.0` or more |

</details>

<a id="pacing"></a>
## Sequences and cinematics

### Sequence

Runs a list of steps in order. The game stores the current step, so you do not need a variable for it.

```nova
sequence(
  key = "opening",
  steps = [
    {
      after = 2,
      actions = [
        narrative_cue(
          speaker = "Capt. Halloran",
          text = "Kestrel, you are cleared to burn.",
        ),
      ],
    },
    { after = 8.4, actions = [objective(id = "b1_burn", text = "Fly to BEACON 1.")] },
  ],
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `key` | string | required | the key of the sequence in this scenario |
| `steps` | list | required | the steps in order. The list needs at least one step |

Fields of a step:

| field | type | default | description |
|---|---|---|---|
| `after` | seconds | none | the time to wait after the previous step |
| `until` | event and filters | none | an event to wait for. All its filters must pass |
| `deadline` | seconds | none | the maximum time to wait for the event. It is required if the step has `until` |
| `actions` | list | `[]` | the actions of the step |

A step can have `after` and `until`. Both start at the same time, and the step runs when both are complete. A step without them runs immediately after the previous step.

```nova
{
  after = 6,
  until = {
    name = on_update,
    filters = [
      expression(equal(term(factor(name("surveyed"))), term(factor(literal(number(1)))))),
    ],
  },
  deadline = 600,
  actions = [],  // the beat
},
```

If the event of a step does not fire, the next steps do not run. For this reason, a step with `until` needs a `deadline`. When this time is over, the sequence stops and the game writes an error to the log. Lint reports an error for a step with `until` and without `deadline`.

The times use the scenario clock. This clock does not run while the game is paused.

Only one sequence with the same key can run at a time. If you start a second one, the game refuses it and writes a message to the log. After the sequence is complete, you can use its key again. Several handlers can start the same sequence if only one of them can run, for example one handler for each way to win.

The actions of a step run together in one frame. All rules for handlers also apply to a step. For example, do not use an objective and a line of dialogue in the same step. A step can also start another sequence.

**Sequence or handler.** Use a sequence if an action only has to wait for a time or an event. Use a handler if the game must check a condition at this time, for example to select one of two lines or to check if a fight is still active. A step does not check conditions when its wait ends.

</details>

### Cinematic

Runs a list of steps in the same way as a [`Sequence`](#sequence), but the player can skip it if you allow it. Use a `Cinematic` for scenes that take the camera and the controls from the player. Use a `Sequence` for steps that must always run to the end.

```nova
cinematic(
  key = "strike_approach",
  skippable = true,
  steps = [
    {
      after = 0,
      actions = [
        suspend_player_control(()),
        set_camera_anchor(
          anchor = "cutter",
          offset = (440, 25, -235),
          frame = world,
          look_at = object("warship"),
        ),
      ],
    },
    {
      after = 14,
      actions = [
        narrative_cue(
          speaker = "Unknown Signal",
          text = "- vessel this net -",
        ),
      ],
    },
  ],
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `key` | string | required | the key of the cinematic in this scenario. Both cinematic events contain it |
| `skippable` | bool | required | with `true`, the player can skip the cinematic, if a skip loses nothing. See the rule below |
| `steps` | list | required | the steps in order, with the same fields as in `Sequence`: `after`, `until`, `deadline` and `actions` |

**Events at the end.** Two events fire when a cinematic ends. Write handlers for them:

- [`OnCinematicFinished`](../events/#cinematic-endings) fires each time the cinematic ends: after the last step, after a skip, after `CancelCinematic`, or when a step reaches its `deadline`. Use it to release the camera, to return the controls and to post the next objective.
- [`OnCinematicSkipped`](../events/#cinematic-endings) fires before it if the player skips the cinematic. Use it for the results of the steps that did not run, such as spawned or removed objects and variables.

Use the filter [`cinematic(key = "...")`](../filters/#cinematic) for both events. Without it, the handler runs for each cinematic. If the key in the filter does not exist, lint reports an error and the scenario does not load.

You must always set `skippable`. Use `false` only for a good reason, for example for a cinematic of three seconds. The player can never skip a cinematic behind the outcome screen.

**When the player can skip.** The steps that did not run are lost after a skip. So `skippable = true` is not always enough:

| steps contain | `OnCinematicSkipped` handler for this cinematic | the player can skip |
|---|---|---|
| only the actions in the list below | not necessary | yes |
| other actions | no | no, and lint reports a warning |
| other actions | yes | yes |

These actions can be lost without a problem: `set_camera`, `set_camera_anchor`, `release_camera`, `suspend_player_control`, `resume_player_control`, `narrative_cue`, `cinematic_title`, `play_sound`, `screenshot` and `debug_message`. All other actions change the scenario, for example spawns, variables, objectives, relations, music, timers and a `Sequence`.

The game checks only that the handler exists. It does not check what the handler does, so make sure that it sets everything that the other steps leave behind.

**The keybind ribbon.** The HUD hides the keybind ribbon during a cinematic, and while a [`CinematicTitle`](#cinematictitle) or an outcome screen shows.

**The skip message.** If the player can skip the cinematic, the HUD shows `HOLD <KEY>  SKIP SCENE` at the bottom center, above the black bar of a [`CinematicTitle`](#cinematictitle). It shows the current key or gamepad button of the player for `cinematic_skip`. The message appears 0.75 s after the start and disappears when the cinematic ends. A scenario cannot hide it. The player hides it together with the HUD.

**How the player skips.** The player holds the key for 0.7 s to end a skippable cinematic. A short press advances dialogue, even in a cinematic that cannot be skipped. After the last queued line, it can end the wait for the next dialogue beat. That beat may include camera cuts. A beat with an event gate, a gameplay action, an objective, a blend, or the end of the cinematic keeps its wait.

**The other steps do not run after a skip.** The lines of dialogue of the cinematic also leave the screen, but they stay in the Comms log. Put all changes that the world still needs into the `OnCinematicSkipped` handler.

The skip key does not work in the first 0.75 s. The player often still holds a key from the game at this time, and the cinematic would end immediately.

**A `Sequence` inside a cinematic continues after a skip.** If a line of dialogue must stop with the cinematic, put it into the steps of the cinematic.

</details>

### PickOne

Runs one action from a list. The game picks it at random, and each action has the same chance. Use it for a line of dialogue that repeats, so that the player does not hear the same words each time.

```nova
pick_one(choices = [
  narrative_cue(speaker = "Control", text = "Contact ahead."),
  narrative_cue(speaker = "Control", text = "New contact on the radar."),
  narrative_cue(speaker = "Control", text = "Another ship is close."),
])
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `choices` | list | required | the actions to pick from. The list needs at least one action |

The game picks again each time the action runs, so the same action can run two times in a row. To run several actions together, put them into a [`Sequence`](#sequence) and use the sequence as one of the choices.

The picks use the game's own random numbers, so a run that starts with a fixed seed repeats the same picks. A saved game keeps them, so a load does not change which actions come next.

Lint checks each action in the list. It reports an error, and the scenario does not load, if the list is empty or if one of the actions has an error. The choices can use the same object id, because only one of them runs.

A pick inside a [`Cinematic`](#cinematic) can be lost in a skip only if this is true for all its choices.

</details>

### CancelCinematic

Ends a cinematic that is running.

```nova
cancel_cinematic(key = "strike_approach")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `key` | string | required | the key of the cinematic. If no `Cinematic` uses this key, lint reports a warning |

[`OnCinematicFinished`](../events/#cinematic-endings) fires, and `OnCinematicSkipped` does not fire. If the cinematic is not running, the action does nothing.

</details>

### CinematicTitle

Shows a title with a place, a date and one line of text at the top of the screen, between two dark bars. The title moves in and fades out.

```nova
cinematic_title(
  corner = top_left,
  location = "SECTOR M, THE RINGS OF SATURN",
  date = "Y0",
  note = "The EWI carrier Meridian: a refinery that moves to the ice.",
  seconds = 9,
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `corner` | `top_left` \| `top_right` \| `bottom_left` \| `bottom_right` | required | has no effect: every title is at the top left |
| `location` | string | required | the place. It has the largest text |
| `date` | string | required | the time, such as a year or a date. If it is empty, the title does not show this line |
| `note` | string | required | one line of text. If it is empty, the title does not show this line |
| `seconds` | number | required | the time for which the title is visible, from its first movement to the end of its fade |

**End of the title.** The title disappears after `seconds`, also if the cinematic was cancelled. If the player skips the cinematic that shows the title, the title disappears immediately. You do not need an action to remove it. To keep the first line of dialogue away from the title, give its step an `after` time of `seconds` or more.

**One title at a time.** A second title replaces the first one immediately.

**The line over the title.** The game shows the name of the campaign over the title, or the name of the scenario if no campaign lists it. You do not write this line.

**Pause and short times.** The time of the title does not run while the game is paused. The last line arrives 1.1 s after the start and the fade takes 0.5 s, so use 3 seconds or more.

</details>

### ScreenEffect

Shows an effect over the whole screen. `alert` is a glow that pulses around the edge of the screen, and the middle of the screen stays clear. Dialogue, the HUD and the black bars of a `CinematicTitle` draw over it.

```nova
screen_effect(
  effect = alert,
  color = srgba(red = 1, green = 0.1, blue = 0.08, alpha = 1),
  intensity = 0.8,
  seconds = 5.12,
  pulses = 4,
  sound = "dep://base/sounds/ship_alert.wav",
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `effect` | `alert` | required | the effect |
| `color` | color | required | the colour as `srgba(..)`, with each value from 0 to 1. `alpha` must be more than 0 and scales the strength |
| `intensity` | number | required | the strength of a pulse at its peak: more than 0, at most 1 |
| `seconds` | number | required | the time for which the effect is visible, with its fades: more than 0, at most 60 |
| `pulses` | integer | required | how many times the effect pulses in `seconds`: 1 or more, and at most 3 in one second |
| `sound` | sound | none | an alarm that plays at the start of each pulse |

If a value is outside its limits, lint reports an error and the scenario does not start. Faster pulses can cause a seizure, so the game does not permit them.

**End of the effect.** The effect fades out at the end of `seconds`. To end it and its sound earlier, use [`ClearScreenEffect`](#clearscreeneffect). It disappears immediately if the player skips the cinematic that shows it, or if [`CancelCinematic`](#cancelcinematic) ends that cinematic. The outcome screen and the end of the scenario also remove it, and no effect shows behind an outcome screen.

**One effect at a time.** A second effect replaces the first one immediately.

**Pause.** The time of the effect does not run while the game is paused.

**With a sound.** The sound plays from its start at each pulse, on the same clock as the glow. Use a short clip that loops cleanly, and make one pulse as long as the clip. `ship_alert.wav` of the base game is one call of 1.28 seconds, so 4 pulses take 5.12 seconds. When the effect ends, its sound stops too.

</details>

### ClearScreenEffect

Ends the [`ScreenEffect`](#screeneffect) that plays, and its sound.

```nova
clear_screen_effect(())
```

<details class="explain">
<summary>Show explanation</summary>

The action has no fields. If no effect plays, it does nothing.

The player can pass a line of dialogue early, so the time of an effect can be longer than the lines it belongs to. Put this action in the step with the line that must be free of the effect.

</details>

<a id="flow-outcomes-transitions"></a>
## Actions for the end of a scenario

### Outcome

Ends the scenario with the gold VICTORY or the red DEFEAT screen, with an optional text and buttons. The game stops on its last frame, or plays a cinematic of an [`OnOutcome`](../events/#onoutcome) handler first.

```nova
outcome(kind = defeat, message = "The cutter is lost.")
next_scenario(scenario_id = "the_wreck", linger = true)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `outcome` | kind | required | `victory` or `defeat`. In a `.nova` file, this field is `kind` |
| `message` | string | none | the text below VICTORY or DEFEAT |
| `auto_advance_secs` | number | none | the time in real seconds after which the next scenario starts. The player can also press the button earlier. The maximum is 300 s. The field works only with a `NextScenario` with `linger = true` |

This action only shows the screen. To set what comes next, add [`NextScenario`](#nextscenario) with `linger = true`. The screen then has the button Continue (Victory) or Retry (Defeat). Without it, the screen has only the button Main Menu.

The VICTORY screen waits until the last line of dialogue is finished or passed. The scenario continues until then, and `OnOutcome` fires when the screen appears. The DEFEAT screen appears immediately.

**What leaves the screen.** Both screens remove a [`CinematicTitle`](#cinematictitle). The DEFEAT screen also removes all lines of dialogue, but they stay in the Comms log.

**The first outcome is final.** A later `Outcome` does nothing, also while a VICTORY screen is still waiting. The next scenario of the first outcome also stays.

**A cinematic behind the screen.** Without a handler for [`OnOutcome`](../events/#onoutcome), the game stops when the screen appears. With a handler, its cinematic plays behind the screen, and the game stops when the cinematic ends.

Use `linger = true` for this `NextScenario`. With `linger = false`, the next scenario replaces the outcome: the player sees no screen, and `OnOutcome` does not fire. Lint reports a warning for this.

</details>

### NextScenario

Starts another scenario. It can start immediately, after a delay, or when the player continues.

```nova
next_scenario(scenario_id = "the_wreck", linger = true)
```

<details class="explain">
<summary>Show explanation</summary>

There are three forms:

- **Immediately:** with `linger = false` and no `delay`, the next scenario starts in the next frame.
- **After a delay:** with `linger = false, delay = 4`, the game continues for four seconds and the next scenario then starts. The player can read a line of dialogue in this time. The delay does not run while the game is paused. The player can press Enter to skip it.
- **When the player continues:** with `linger = true`, the game waits until the player presses Enter or down on the D-pad, or selects Continue or Retry on the outcome screen.

| field | type | default | description |
|---|---|---|---|
| `scenario_id` | string | required | the id of the next scenario. Lint reports an error if it does not exist |
| `linger` | bool | required | `true` waits for the player. `false` starts the scenario immediately or after `delay` |
| `delay` | number | none | the delay in seconds for `linger = false`. The maximum is 300 s, and lint reports a warning above 60 s. It has no effect with `linger = true` |

If a scenario uses `NextScenario` again before the change, the new action replaces the old one, and its delay starts again. After an [`Outcome`](#outcome), only the first `NextScenario` counts.

A menu background scenario cannot use `NextScenario`, and lint reports an error. Use [`BackdropDone`](#backdropdone) there.

</details>

### BackdropDone

Reports that a menu background scenario is finished. One second later, the menu shows the next one.

```nova
backdrop_done(())
```

<details class="explain">
<summary>Show explanation</summary>

The action has no fields. The menu selects the next background. It shows all backgrounds in a random order before it repeats one. If there are two or more, it does not show the same one twice in a row.

- Each scenario with `role = backdrop` must use this action, or lint reports an error. If the scene has no end, use a timer. The base backgrounds use a timer of 150 s.
- In all other scenarios, lint reports an error for this action.
- The second before the change does not run while the game is paused. If the scenario uses the action again in this time, nothing changes.

</details>

<a id="ship-state"></a>
## Actions for ships and stations

### Ship capabilities

Enables or disables one capability of a ship. A tutorial can use it to introduce the commands one after the other. For example, a scenario can disable GOTO until the player learns to lock a beacon.

There is one action for each capability: `SetShipCapabilityStop`, `SetShipCapabilityGoto`, `SetShipCapabilityOrbit`, `SetShipCapabilityLock`, `SetShipCapabilityRcs` and `SetShipCapabilityPointDefense`. All six have the same two fields. The seventh capability, `dock_enabled`, has no action. You can set it only when you
spawn the ship.

```nova
set_ship_capability_goto(id = "player_spaceship", enabled = true)
// The battery answers a salvo by itself - until this takes it away.
set_ship_capability_point_defense(id = "player_spaceship", enabled = false)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the ship |
| `enabled` | bool | required | `true` enables the capability, `false` disables it |

The capability belongs to the ship. If the ship loses its flight computer, its capabilities do not change. Do not disable STOP without a good reason, because the player uses it to end a maneuver.

To set the capabilities at the spawn, use the [`capabilities`](../objects/#capabilities) block of the ship.

</details>

### SetAllegiance

Changes the allegiance of a ship. For example, spawn a `neutral` ship and change it to `enemy` after an event.

```nova
set_allegiance(id = "magpie", allegiance = enemy)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the ship. Lint reports an error if it does not exist |
| `allegiance` | allegiance | required | `player`, `enemy` or `neutral` |

</details>

### Helm orders

The six actions below control the helm of a ship of the scenario. The ship must have `controller = none` or an AI controller. See [Spaceship](../objects/#spaceship). They work for the ship of the player only while [`SuspendPlayerControl`](#suspendplayercontrol) disables its controls, because the input of the player cancels each autopilot maneuver. Lint reports an error for an order to this ship in a scenario that never disables the controls, and the game refuses the action while the controls are enabled. `ResumePlayerControl` cancels an order that still runs.

An order has priority over the AI. While the order is active, the AI does not fly the ship, but it still finds targets and shoots. After the order, the AI flies the ship again. You can use this to send a patrol ship to a position for a mission.

The ship uses its own flight computer and thrusters for the order. A ship without a working flight computer cannot turn. A ship without thrusters cannot move, but it can shoot.

A ship can have only one order at a time: `Move`, `Align`, `Stop`, `Patrol` or `Orbit`. A new order cancels the old one. Each order has a key. To wait for an order, use the [order events](../events/#onshipordercomplete) with a [`ShipOrder`](../filters/#shiporder) filter, for example in the `until` field of a
[`Sequence`](#sequence).

After `Move`, `Stop` and `Patrol`, the order ends and an AI ship returns to its normal behavior. After `Align` and `Orbit`, the ship holds its direction or its orbit until it gets another order.

### MoveShipTo

Flies a ship to a position with the GOTO maneuver. The ship uses its own thrusters to accelerate and brake.

```nova
move_ship_to(
  order = "close_the_gap",
  ship = "warship",
  position = (0, 0, -1200),
  arrival_standoff = 60,
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `order` | string | required | the key of the order. The order events contain it. An empty key is a lint error |
| `ship` | string | required | the id of a ship without a controller or with an AI controller. Lint reports an error for an unknown id. For the ship of the player, see [Helm orders](#helm-orders) |
| `position` | meters `(x, y, z)` | required | the target position in the world |
| `arrival_standoff` | meters | none | the distance between the outside of the ship and the target position at the end. With `0`, the ship touches the position |

The order is complete when the ship is inside the `arrival_standoff` distance and has stopped. [`OnShipOrderComplete`](../events/#onshipordercomplete) then fires with the kind `Move`.

The default distance is 500 m. Set `arrival_standoff` if the ship must stop nearer to the position. The distance starts at the outside of the ship, so a large and a small ship stop at the same distance from the position. The value applies only to this order. After the order, the ship uses its own distance
again.

GOTO routes around eligible obstacles, and gravity can affect the path. Test the final approach for clearance and gravity effects.

</details>

### ForceAlign

Turns a ship toward a position and holds this direction. The ship does not use its thrusters to fly, so its velocity does not change.

```nova
force_align(
  order = "bore_on_target",
  ship = "warship",
  look_at = (0, 0, 0),
  tolerance_degrees = 1.5,
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `order` | string | required | the key of the order. The order events contain it |
| `ship` | string | required | the id of a ship without a controller or with an AI controller |
| `look_at` | meters `(x, y, z)` | required | the position to which the front of the ship points |
| `tolerance_degrees` | number | required | the maximum angle to the target direction at which the order is complete. It must be finite and not negative. If not, the game refuses the order |

Use this order to aim a [railgun](../sections/#railgun), because a railgun cannot turn. Turn the ship, wait until the order is complete, and then fire. The ship holds the direction until it gets another helm order, so it can fire several railguns at the same target.

With a small tolerance, the ship must also turn very slowly before the order is complete. With a larger tolerance, a small rotation is permitted. A ship that rotates fast can need a long time.

</details>

### StopShip

Stops a ship with the STOP maneuver that the player also uses. The ship turns and brakes with its thrusters, so it needs time.

```nova
stop_ship(order = "hold_here", ship = "warship")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `order` | string | required | the key of the order. The order events contain it |
| `ship` | string | required | the id of a ship without a controller or with an AI controller |

When the maneuver ends, [`OnShipOrderComplete`](../events/#onshipordercomplete) fires with the kind `Stop`. The ship can then still move slowly. In the direction in which it brakes, its speed is at most 2 m/s. In other directions, it can be up to 7.5 m/s. A ship with RCS removes the rest of the speed with its RCS thrusters. If the
ship is already this slow, the order is complete almost immediately. If the ship must be slower, also use a [`Speed` query](../expressions/#queries-and-watched-variables).

</details>

### PatrolShip

Flies a ship one time along a list of waypoints. The ship visits all waypoints in order and returns to the first one. The order is then complete.

```nova
patrol_ship(
  order = "sweep_the_belt",
  ship = "picket",
  waypoints = [(0, 0, -800), (900, 0, -800), (900, 0, 0)],
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `order` | string | required | the key of the order. The order events contain it |
| `ship` | string | required | the id of a ship without a controller or with an AI controller |
| `waypoints` | list of meters `(x, y, z)` | required | the positions in order. Lint reports an error for an empty list |

At the end, [`OnShipOrderComplete`](../events/#onshipordercomplete) fires with the kind `Patrol`. Use the action again for another round. Use [`ClearShipOrder`](#clearshiporder) to stop the ship on its way.

For a patrol without an end, use the `patrol` field of the AI controller. See [Spaceship](../objects/#spaceship).

</details>

### OrbitShip

Flies a ship into a stable orbit around a gravity well with the ORBIT maneuver. The ship then stays in this orbit.

```nova
orbit_ship(order = "take_the_ring", ship = "surveyor", well = authored("planetoid"))
orbit_ship(order = "park", ship = "surveyor", well = nearest_to_ship)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `order` | string | required | the key of the order. The order events contain it |
| `ship` | string | required | the id of a ship without a controller or with an AI controller |
| `well` | `authored(id)` or `nearest_to_ship` | required | the gravity well. `authored` uses the id of an object that this scenario spawned, and lint reports an error if it does not exist. `nearest_to_ship` uses the gravity well that pulls the ship at the start of the order, or the one with the nearest surface. It must have a stable orbit. It can also be an object of the generated world. The orbit can cross another planet. After an interruption, the ship can select another gravity well |

[`OnShipOrderComplete`](../events/#onshipordercomplete) fires with the kind `Orbit` when the orbit is stable. The ship then stays in the orbit until it gets another order.

The order fails if no gravity well fits, if more than one fits, or if the ship cannot have a stable orbit there. See [`OnShipOrderFailed`](../events/#onshiporderfailed). If two gravity wells have the same distance for `nearest_to_ship`, the ship uses the one with the lower id.

If the gravity well disappears after the orbit was stable, for example because its sector unloads, the order ends without an event. The order does not start again when the sector loads.

</details>

### ClearShipOrder

Cancels the current helm order of a ship.

```nova
clear_ship_order(ship = "warship")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `ship` | string | required | the id of the ship |

A ship without a controller keeps its velocity. An AI ship returns to its normal behavior in the next frame.

[`OnShipOrderCanceled`](../events/#onshipordercanceled) fires, and `OnShipOrderComplete` does not fire. If the order was [`MoveShipTo`](#moveshipto), the ship uses its own arrival distance again. If the ship has no order, the action does nothing.

</details>

### ZeroShipMotion

Sets the velocity and the rotation speed of a ship to zero immediately, without a maneuver. It is not a helm order, so it fires no order events and does not cancel an order. It also works for the ship of the player.

```nova
zero_ship_motion(id = "kaveri")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the ship. The ship can have each type of controller |

Use it in a cinematic, while the camera does not show the ship. The helm order [`StopShip`](#stopship) needs time, and this action does not. If the player cannot control the ship during a long dialogue, this action prevents a collision with an asteroid.

If the ship still uses its thrusters, it moves again in the next tick. For the ship of the player, also use [`SuspendPlayerControl`](#suspendplayercontrol). For a ship with an order, also use [`ClearShipOrder`](#clearshiporder).

</details>

<a id="forced-fire"></a>
### ShipScan

A ship sends out pulses, each with a short flash on the ship. Each ship or station that a pulse reaches lights up as an outline of its hull, and corner brackets close on it. Near hulls answer first. Where brackets would cross, only the match or the nearest hull keeps them.

```nova
ship_scan(
  ship = "player",
  seconds = 12.8,
  pulses = 3,
  target = "wreck",
  color = srgba(red = 0.2, green = 1, blue = 0.5, alpha = 1),
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `ship` | id | required | the ship that scans |
| `seconds` | number | required | the time of the full scan: more than 0, at most 60 |
| `pulses` | integer | required | how many pulses leave the ship, one after the other |
| `target` | id | none | the ship or station that the scan finds. After the last pulse, its outline and its brackets stay lit for the time of one pulse |
| `color` | color | required | the color of the flash, the outlines and the brackets |

All pulses of a scan take the same time, at least 1 second. If a value is outside its limits, lint reports an error and the scenario does not start.

The scan decides nothing. To wait for its result, use a [`Sequence`](#sequence) of the same length. `ship_scan.wav` of the base game is the sound of one pulse, 2.4 seconds. Play it with [`PlaySound`](#playsound) and the category `scan`, which is quiet enough to repeat.

The player can fly during the scan. A saved game does not keep a scan that runs.

</details>

### Fire weapons

The two actions below fire weapons. They do not change the helm order of the ship, and you can use both at the same time.

They work only for a ship without a controller. You cannot use them for the ship of the player or for an AI ship, because an AI ship selects its own targets and fires its own weapons.

### ForceRailgunFire

Fires one [railgun](../sections/#railgun) of a ship without a controller.

```nova
force_railgun_fire(ship = "warship", section = "spinal")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `ship` | string | required | the id of a ship without a controller |
| `section` | string | required | the id of the railgun section. Lint reports an error if the ship does not have this section or if it is not a railgun |

The action does not aim. The railgun fires in the direction in which the ship points at the end of the charge. Use [`ForceAlign`](#forcealign) to turn the ship. The charge time, magazine, reload, recoil and sounds are the same as for all railguns.

The action fires one shot. If the magazine is empty, the railgun reloads first and then fires. Use the action again for a second shot.

</details>

### ForceTorpedoFire

Launches one torpedo from a [torpedo bay](../sections/#torpedo) of a ship without a controller at a target.

```nova
force_torpedo_fire(ship = "battery_west", section = "bay", target = "patrol_ship")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `ship` | string | required | the id of a ship without a controller |
| `section` | string | required | the id of the torpedo bay. Lint reports an error if it does not exist or is not a torpedo bay |
| `target` | string | required | the id of the target ship. Lint reports an error if it does not exist |

The fire rate and the ammunition of the bay also apply to this launch. The point defense of the enemy can shoot at the torpedo. The conditions for an AI launch, such as range, angle and line of sight, do not apply.

If the target does not exist, the bay does not launch. The action launches one torpedo.

</details>

### SetInfiniteAmmo

Gives all weapons of a ship unlimited ammunition, or removes it. You can use it for a training level.

```nova
set_infinite_ammo(id = "player_spaceship", enabled = true)
set_infinite_ammo(id = "player_spaceship", enabled = false)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the ship. Lint reports an error if it does not exist |
| `enabled` | bool | required | `true` enables unlimited ammunition, `false` disables it |

With `true`, the weapons fire without using their magazines. With `false`, each weapon has its normal magazine again, and the magazine is full. The game does not restore the earlier number of rounds.

If you use the same value twice, the second action has no effect. A weapon with an `unlimited` magazine does not change.

The action does not use or change the ammunition items in the [inventory](../objects/#inventory) of the ship. For the normal reload, see [Turret `reload`](../sections/#turret).

</details>

### RefillAmmo

Fills the magazines of a ship.

```nova
refill_ammo(id = "player_spaceship")                            // every weapon
refill_ammo(id = "player_spaceship", section = "turret_dorsal")  // just one
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `id` | string | required | the id of the ship. Lint reports an error if it does not exist |
| `section` | string | none | the id of one weapon section. If you omit it, the action fills the magazines of all weapons |

Each magazine is full after the action, and a reload that is running stops. The action has no effect on weapons with an unlimited magazine or with unlimited ammunition from [`SetInfiniteAmmo`](#setinfiniteammo).

The action does not use ammunition items from the [inventory](../objects/#inventory) of the ship.

</details>

<a id="ai-constraints"></a>
### AI limits and ranges

The three actions below change how far an AI ship follows an enemy, how far it detects enemies, and at which distance it shoots at torpedoes. They work only for a ship with an AI controller. For other ships, lint reports an error.

Each action has one optional value. Set the value to change the behavior, or omit it to restore the default. While the ship has a helm order, the AI does not fly the ship, so you see the change only after the order.

To set these values at the spawn, use the fields `leash`, `engage_range` and `pd_range` of the AI controller. See [Spaceship](../objects/#spaceship).

### SetAILeash

Limits the fight of an AI ship to a sphere, or removes this limit. If the ship leaves the sphere, it stops the fight and returns.

```nova
set_ai_leash(ship = "picket", leash = { center = (0, 0, -800), radius = 2000 })
set_ai_leash(ship = "picket")  // let it chase freely
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `ship` | string | required | the id of an AI ship |
| `leash` | leash | none | `{ center = ..., radius = ... }` sets or changes the limit. If you omit it, the action removes the limit |
| `leash.center` | meters `(x, y, z)` | required | the center of the sphere in the world |
| `leash.radius` | meters | required | the radius of the sphere. It must be above 0 |

Use a larger radius if a guard ship must follow the player farther. Without a limit, the ship follows its target everywhere. The center is a fixed position and does not move with the ship.

</details>

### SetAIEngageRange

Changes the distance at which an AI ship detects enemies, or restores the default of 4 km.

```nova
set_ai_engage_range(ship = "watchtower", range = 16000)
set_ai_engage_range(ship = "watchtower")  // back to the default
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `ship` | string | required | the id of an AI ship |
| `range` | meters | none | the distance, such as `16000`. It must be above 0. If you omit it, the action restores the default |

With a large value, the ship attacks targets that other ships do not detect. With a small value, it ignores a fight near it. If you reduce the value during a fight, the ship keeps its current target.

</details>

### SetAIPointDefenseRange

Changes the distance at which the turrets of an AI ship shoot at torpedoes, or restores the default of 1.5 km.

```nova
set_ai_point_defense_range(ship = "escort", range = 600)
set_ai_point_defense_range(ship = "escort")  // back to the default
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `ship` | string | required | the id of an AI ship |
| `range` | meters | none | the distance, such as `600`. It must be above 0. If you omit it, the action restores the default |

With a small value, the ship destroys torpedoes near it, where the player can see it. The bullets of the turret reach about 1.8 km. With a larger value, the first shots cannot hit, so a larger value has no advantage.

</details>

### GrantCredits

Gives credits to a ship or a station, or takes credits from it.

```nova
grant_credits(ship = "player", amount = 500)    // grant 500 cr
grant_credits(ship = "player", amount = -200)   // charge 200 cr
grant_credits(ship = "$other_id", amount = 50)  // under on OnJobHandedIn: the hull that handed the job in
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `ship` | string | required | the id of a ship or a station. You can use the id of the ship from `SpawnStartRole`. In an [`OnJobHandedIn`](../events/#onjobhandedin) handler, you can use `$other_id` for the ship that handed in the job |
| `amount` | integer | required | the number of credits to add. A negative number removes credits |

The action changes the credits by the complete amount or not at all. The credits of a ship are always between 0 and 4,294,967,295 cr. If the action cannot run, it changes nothing, writes an error to the log and fires [`OnActionRefused`](../events/#onactionrefused) with one of these reasons:

| `reason` | cause |
|---|---|
| `insufficient_credits` | the ship has fewer credits than the action must remove |
| `credit_overflow` | the credits would be above the maximum |
| `unknown_ship` | no ship or station with this id exists, or the ship that handed in the job no longer exists |

`$other_id` is always the ship that handed in the job, also if the player uses Switch before the action runs. If this ship no longer exists, the game refuses the action.

If the credits change, [`OnCreditsChanged`](../events/#hold-events) fires with the cause `Scenario`. Its `id` is empty for a ship that the player left with Switch. Lint reports an error for an `amount` of 0, for the id of an object that is not a ship or a station, for the id of a generated object, and for other values with `$`.

</details>

### GiveItems

Adds items to the cargo of a ship or a station.

```nova
give_items(ship = "player", item = "base/IronOre", count = 4)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `ship` | string | required | the id of a ship or a station. You can use the id of the ship from `SpawnStartRole` |
| `item` | item id | required | the id of the [item](../objects/#inventory) |
| `count` | whole number | required | the number of items to add. It must be 1 or more |

The action adds all items or none. If it cannot run, it writes an error to the log and fires [`OnActionRefused`](../events/#onactionrefused):

| `reason` | cause |
|---|---|
| `hold_full` | the items are heavier than the free cargo |
| `unknown_ship` | no ship or station with this id exists |

The Inventory tab shows the new items. The action does not fire `OnPickedUp` or `OnTraded`. To check the result, use [`entity("id").items("Item")`](../expressions/#queries-and-watched-variables). Lint reports an error, and the scenario does not load, for a `count` of 0, for an unknown item, for the id of an object that is not a ship or a
station, and for the id of a generated object.

</details>

### TakeItems

Removes items from the cargo of a ship or a station. The items do not appear as canisters in the world.

```nova
take_items(ship = "player", item = "base/IronOre", count = 4)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `ship` | string | required | the id of a ship or a station. You can use the id of the ship from `SpawnStartRole` |
| `item` | item id | required | the id of the [item](../objects/#inventory) |
| `count` | whole number | required | the number of items to remove. It must be 1 or more |

The action removes all items or none. If it cannot run, it writes an error to the log and fires [`OnActionRefused`](../events/#onactionrefused):

| `reason` | cause |
|---|---|
| `short_items` | the cargo contains fewer items than `count` |
| `unknown_ship` | no ship or station with this id exists |

As for [`GiveItems`](#giveitems), no cargo event fires, and the same mistakes are lint errors.

</details>

### PostJob

Posts a delivery job on the job board of a station in a generated world.

```nova
on OnDocked once ore_run_posted {
  post_job(
    station = "$id",
    key = "ore_run",
    item = "base/IronOre",
    count = 4,
    reward_cr = 250,
  )
}
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `station` | `$id` or `$other_id` | required | the station that posts the job. The id comes from the event |
| `key` | string | required | the name of the job. The job events contain it as `post_key` |
| `item` | item id | required | the id of the necessary [item](../objects/#inventory) |
| `count` | whole number | required | the necessary number of items. It must be 1 or more |
| `reward_cr` | whole number | required | the reward in credits. It must be 1 or more |

The game generates the id of a station, so you cannot write it. Use `$id` for the main object of the event or `$other_id` for the second object. For [`OnDocked`](../events/#docking-lifecycle), `$id` is the station with which the player docked.

The job is in the Jobs tab together with the other jobs of the station. The player brings the items to this station and hands in the job there. The player always gets the full reward, and the credits of the station do not change. The job has no time limit and stays until the player hands it in or drops it. The save contains it.

A `key` starts with a lowercase letter. It can contain lowercase letters, digits and `_`. The id of the job is `<station id>#<key>`. The four [job events](../events/#job-events) also fire for this job. Compare `event.post_key` with the key to find it:

```nova
on OnJobHandedIn {
  filter expression(equal(term(factor(event("post_key"))), term(factor(literal(string("ore_run"))))))
  narrative_cue(speaker = "Dockmaster", text = "That ore keeps us running.")
}
```

A station can use each key only one time in a game. If the action cannot run, it posts nothing, writes an error to the log and fires [`OnActionRefused`](../events/#onactionrefused):

| `reason` | cause |
|---|---|
| `duplicate_job` | the station already offers a job with this key, or the player has accepted, handed in or dropped one |
| `no_job_board` | the object is not an active generated station with a job board |
| `unknown_station` | no object with this id exists |

Lint reports an error, and the scenario does not load, in these cases:

- `station` is not `$id` or `$other_id`, or the event does not have this field.
- The action is in a step of a [`Sequence`](#sequence) or a [`Cinematic`](#cinematic). A step has no event fields.
- The `key` is not valid, `count` or `reward_cr` is 0, or the item does not exist.
- The scenario has no generated world.

</details>

### SetRelation

Sets the relation of a civilization with the player in a generated world: `ally`, `neutral` or `enemy`.

```nova
on OnDocked {
  set_relation(body = "$id", relation = enemy)
}
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `body` | `$id` or `$other_id` | required | an object of the civilization. The id comes from the event |
| `relation` | `ally` / `neutral` / `enemy` | required | the new relation |

You cannot write the id of a civilization. Use an object that belongs to it: an active generated station, or a generated ship that is not neutralized. `$id` is the main object of the event, and `$other_id` is the second object. For [`OnDocked`](../events/#docking-lifecycle), `$id` is the station with which the player docked.

The relation changes immediately. The game also deletes the counts of attacks and completed jobs and ends a provocation. The ships and stations of the civilization change their allegiance in the same frame, and [`OnRelationChanged`](../events/#onrelationchanged) fires. The relations of the neighbour civilizations do not change. If the
civilization already has this relation, nothing changes and no event fires.

If the action sets `enemy`, the relation returns to `neutral` after two hours of play without a new attack, or when the player buys a Ceasefire. To keep it, set it again in an `OnRelationChanged` handler. If the action sets the relation that the civilization had at the start of the world, it has no time limit.

If the action cannot run, it changes nothing, writes an error to the log and fires [`OnActionRefused`](../events/#onactionrefused):

| `reason` | cause |
|---|---|
| `unknown_body` | no object with this id exists |
| `no_civilization` | the object does not belong to a civilization. Examples are a station from a scenario, an asteroid and a derelict |

Lint reports an error, and the scenario does not load, in these cases:

- `body` is not `$id` or `$other_id`, or the event does not have this field.
- The action is in a step of a [`Sequence`](#sequence) or a [`Cinematic`](#cinematic). A step has no event fields.
- The scenario has no generated world.

</details>

### SetStationPriceMultiplier

Changes what the player pays for stock at a living station. The same
multiplier applies when the station supplies missing parts for Refit or
Rebuild.

```nova
set_station_price_multiplier(station = "service_depot_12", multiplier = 0)
```

| Field | Type | Description |
|---|---|---|
| `station` | required object id | a living station spawned by name in this scenario |
| `multiplier` | required number | a finite value of 0 or more. Use 0 for free parts and 1 for normal prices |

The station applies the multiplier to each unit price and rounds to whole
credits. Stock, cargo space, and build requirements still apply. The station
also scales its bids. A station refuses a Sell that would earn zero credits.
The price multiplier stays with the station when the game saves and loads.

Lint reports unknown station ids, non-station targets, and invalid
multipliers. If the station is absent or derelict when the action runs, it
fires [`OnActionRefused`](../events/#onactionrefused) with `unknown_station`.

### GrantResearch

Finishes a [research node](../research/) for the player, with all nodes that it needs. It costs no research packs and no time.

```nova
grant_research(node = "base/pdc_ammo")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `node` | research node id | required | the id of the research node to finish |

The player can use the sections and recipes of these nodes immediately. For example, after `base/pdc_ammo` the player can place a PDC in the Hull tab while docked at a station that offers Refit. The action also removes the finished nodes from the research queue.

If the player already has the node, nothing changes. A node that repeats does not get another level. The action does not fire [`OnResearched`](../events/#ship-and-station-events) and shows no message, so use [`NarrativeCue`](#narrativecue) to tell the player. The research starts again each time a scenario starts.

Lint reports an error, and the scenario does not load, for an unknown node and for the first node of the research tree, because the player always has it.

</details>

<a id="variables-timers-debugging"></a>
## Actions for variables, timers and the log

### TimerStart

Starts a scenario timer. If a timer with this key is already running, it starts again.

```nova
timer_start(key = "orbit_hold", seconds = term(factor(literal(number(8)))))
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `key` | string | required | the key of the timer in this scenario |
| `seconds` | numeric expression | required | the time in seconds until `OnTimerEnd` fires |

The time must be a finite number above 0. For other values, the game writes an error to the log, and a timer that is already running does not change.

Timers do not run while the game is paused. The game removes them at a Retry and at the end of the scenario. To run actions at the end of the timer, use an [`OnTimerEnd`](../events/#ontimerend) handler with a [`Timer`](../filters/#timer) filter.

Use a timer if the game must check a condition at the end of the time. For a list of actions that only wait, use a [`Sequence`](#sequence).

</details>

### TimerCancel

Cancels a running timer. If the key does not exist, the action does nothing.

```nova
timer_cancel(key = "orbit_hold")
```

### VariableSet

Calculates an [expression](../expressions/) with the current variables and stores the result in a variable. The game calculates it each time the handler runs, so you can use `n = n + 1` to count.

```nova
variable_set(
  key = "asteroids_destroyed",
  expression = add(factor(name("asteroids_destroyed")), term(factor(literal(number(1))))),
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `key` | string | required | the variable. The new value replaces the old one. Lint reports an error if it is a watched variable |
| `expression` | expression node | required | the [expression](../expressions/). If the game cannot calculate it, the variable does not change |

In the Mod Editor, the pop-up of this block has the field `Key` and a page `Value`. This page shows one row for each part of the expression, in the same way as for an expression filter. See [the typed form](../expressions/#the-typed-form-in-the-editor).

</details>

### DebugMessage

Writes a line to the log. It works only in debug builds, so start the game with `--features dev`. It has no effect on the game. Use it to check if a handler runs.

```nova
debug_message(message = "gate 3 armed")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `message` | string | required | the text for the log |

</details>

<a id="camera-photo-mode"></a>
## Actions for the camera, controls and skybox

### SetCamera

Sets the camera to a fixed position and direction. The camera stays there until another camera action changes it.

```nova
set_camera(position = (0, 300, 800), look_at = (0, 0, 0))
// Move the camera after a fixed shot is already active.
set_camera(
  position = (0, 100, 500),
  look_at = (0, 0, 0),
  blend = { seconds = 4, easing = smooth },
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `position` | 3-tuple | required | the position of the camera in the world, in meters |
| `look_at` | 3-tuple | required | the position at which the camera looks, in meters. The top of the image points to +Y |
| `blend` | blend | none | `{ seconds = 4 }` moves the camera between fixed positions in four seconds. Entering a fixed view cuts immediately |

**Camera movement with `blend`.** `seconds` is the time of the movement. `easing` is `smooth` (the default) or `linear` for a constant speed, as in `{ seconds = 4, easing = linear }`. A camera action without `blend` cuts immediately and stops any camera movement in progress. A camera pose in the first step of a `Cinematic` also cuts immediately.

If the scenario has no camera, the action does nothing and the game writes a warning to the log.

</details>

### SetCameraAnchor

Attaches the camera to an object at a fixed distance and sets the direction in which it looks. The camera follows the object. For example, a cinematic can show the ship of the player while the player flies it.

```nova
// Over the player's shoulder, watching the carrier come apart.
set_camera_anchor(
  anchor = "cutter",
  offset = (140, 55, -195),
  frame = world,
  look_at = point((-1000, 0, 2500)),
)
// Riding the hull, watching whatever is coming.
set_camera_anchor(
  anchor = "cutter",
  offset = (-165, 30, 70),
  frame = local,
  look_at = object("warship"),
)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `anchor` | object id | required | the id of the object that the camera follows |
| `offset` | 3-tuple | required | the position of the camera relative to the object, in meters |
| `frame` | `local` \| `world` | `local` | with `local`, `offset` turns with the object. With `world`, it does not turn |
| `look_at` | `anchor` \| `offset(x,y,z)` \| `point(x,y,z)` \| `object("id")` | `anchor` | what the camera looks at |
| `blend` | blend | none | moves the camera between offsets within the same view. Entering the view or changing the anchor, offset frame, or look target cuts immediately |

With `local`, the camera always shows the same side of the object. With `world`, the camera keeps the same direction when the object turns. Use `world` while the player flies the ship.

With `offset`, the camera looks at a point at a fixed distance from the `anchor`, in meters. The point uses the same `frame` as the camera position. Use it with `local` to show one part of a ship, for example its docking port.

With `object`, the camera follows an object. If this object is destroyed, the camera looks at the `anchor`. With `point`, the camera looks at a fixed position. Use `point` if the object will be destroyed.

The action changes only the camera. The player can still control the ship. To disable the controls, use [`SuspendPlayerControl`](#suspendplayercontrol), and enable them again after the scene. Use [`ReleaseCamera`](#releasecamera) to return the camera to the player. If the `anchor` does not exist, the camera does not change and the game
writes a warning to the log.

</details>

### ReleaseCamera

Ends all camera actions and returns the camera to the ship of the player.

```nova
release_camera(())
```

<details class="explain">
<summary>Show explanation</summary>

The action has no fields. It ends [`SetCamera`](#setcamera) and [`SetCameraAnchor`](#setcameraanchor). You do not need to set a position for the camera.

If no camera action is active, nothing changes. The action does not enable the controls of the player.

</details>

### SuspendPlayerControl

Disables the controls of the player for flight, camera, targeting and weapons. The game and the scenario continue.

```nova
suspend_player_control(())
```

<details class="explain">
<summary>Show explanation</summary>

The action has no fields. If the player holds a key at this time, the game stops the function of this key. The pause menu and the skip key of a cinematic still work. Physics, timers, AI ships, bullets, torpedoes and camera actions continue.

You can use the action twice without a problem. While the controls are disabled, the ship of the player obeys [helm orders](#helm-orders), for example to arrive and stop in an opening scene. The game enables the controls at the end of the scenario. Always use [`ResumePlayerControl`](#resumeplayercontrol) after the scene.

</details>

### ResumePlayerControl

Enables the controls of the player again after `SuspendPlayerControl`.

```nova
resume_player_control(())
```

<details class="explain">
<summary>Show explanation</summary>

The action has no fields. You can use it twice without a problem. It does not change the camera, so also use [`ReleaseCamera`](#releasecamera) if necessary.

</details>

### Screenshot

Saves an image of the game window as a PNG file. It is a tool for development. Set the camera with `SetCamera`, wait some frames, and then use `Screenshot`.

```nova
screenshot(path = "shots/my_scene.png")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `path` | string | required | the path of the PNG file |

If the environment variable `NOVA_CAPTURE_DIR` is set, a relative path starts in this folder. The game creates missing folders.

</details>

### SetSkybox

Changes the skybox while the scenario runs.

```nova
set_skybox(cubemap = "self://textures/nebula.png", brightness = 700)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | description |
|---|---|---|---|
| `cubemap` | asset path | required | the path of the new cubemap, such as `"self://textures/nebula.png"` |
| `brightness` | number | none | the brightness of the skybox. If you omit it, the brightness does not change. The default at the start of a scenario is 1000 |

The skybox changes when the new image has loaded. If the image cannot load, the skybox does not change and the game writes a warning to the log.

</details>
