# Events

This page lists all events that can start a handler. The `on` line of a handler names one of the 68 events below, such as
`on OnStart` or `on OnEnter`. When the event fires, the game checks the [filters](../filters/) of the handler. If all filters
pass, its [actions](../actions/) run. The examples below belong in the body of a `scenario <id> { ... }` block. Handlers for all
generated worlds belong in a [`world { ... }` block](../scenarios/#handler-scope) in the same file, outside the scenario. They
run only in generated worlds that get their seed from the session.

To run a handler only one time, write [`once <id>`](../scenarios/#once---a-beat-that-happens-one-time) after the event. The game then
removes the handler after its filters pass for the first time. You can use `once` with each event that fires more than one time.

You can also use an event name in the `until` field of a [`Sequence`](../actions/#sequence) step. The step then waits for this event.
It uses the same filters.

All events:

| event | fields | fires when |
|---|---|---|
| [`OnStart`](#onstart) | none | one time, immediately after the scenario loads |
| [`OnResume`](#onresume) | none | one time, immediately after a saved world loads, in place of `OnStart` |
| [`OnUpdate`](#onupdate) | none | in each frame while the scenario runs, is not paused, and has spawned all its objects |
| [`OnTimerEnd`](#ontimerend) | `key` | a scenario timer ends |
| [`OnActionRefused`](#onactionrefused) | `action`, `id`, `reason` | the game refuses an action while the scenario runs, and the action changes nothing |
| [`OnCinematicFinished`](#cinematic-endings) | `cinematic` | a cinematic ends, for each reason |
| [`OnCinematicSkipped`](#cinematic-endings) | `cinematic` | the player skips a cinematic |
| [`OnOutcome`](#onoutcome) | `victory` | the VICTORY or DEFEAT screen appears |
| [`OnDefeated`](#ondefeated) | `id`, `type` | a ship is neutralized, or is destroyed without being neutralized first |
| [`OnDamage`](#ondamage) | `id`, `type`, `hp_fraction` | a hit reduces the HP of a ship |
| [`OnDestroyed`](#ondestroyed) | `id`, `type`, `controlled` | a scenario object is destroyed |
| [`OnNeutralized`](#onneutralized) | `id`, `type` | damage leaves a ship with no working weapon and no working thruster |
| [`OnPointDefenseBlocked`](#onpointdefenseblocked) | `id`, `type` | the turrets of a ship cannot aim at the torpedo that arrives first |
| [`OnEnter`](#onenter) | `id`, `other_id`, `other_type` | a body enters a trigger area |
| [`OnExit`](#onexit) | `id`, `other_id`, `other_type` | a body leaves a trigger area |
| [`OnGotoStart`](#player-maneuver-completion) | `id`, `other_id`, `other_type` | the player starts a GOTO maneuver |
| [`OnGotoComplete`](#player-maneuver-completion) | `id`, `other_id`, `other_type` | the GOTO maneuver of the player reaches its target and stops |
| [`OnStopComplete`](#player-maneuver-completion) | `id`, `type` | the STOP maneuver of the player is complete |
| [`OnMatchComplete`](#player-maneuver-completion) | `id`, `other_id`, `other_type` | the MATCH maneuver of the player reaches the velocity of its target |
| [`OnAutopilotCanceled`](#player-maneuver-completion) | `id`, `type` | the autopilot of the player ends before the maneuver is complete |
| [`OnOrbitStart`](#orbit-lifecycle) | `id`, `other_id`, `other_type` | an ORBIT maneuver starts |
| [`OnOrbitStable`](#orbit-lifecycle) | `id`, `other_id`, `other_type` | the orbit becomes stable |
| [`OnOrbitLap`](#orbit-lifecycle) | `id`, `other_id`, `other_type` | the ship completes one orbit |
| [`OnOrbitUnstable`](#orbit-lifecycle) | `id`, `other_id`, `other_type` | the orbit is no longer stable |
| [`OnOrbitEnd`](#orbit-lifecycle) | `id`, `other_id`, `other_type` | the ORBIT maneuver of a ship ends, and the ship still exists |
| [`OnTravelLockStart`](#lock-lifecycle) | `id`, `other_id`, `other_type` | the player gets a travel lock on a target |
| [`OnTravelLockEnd`](#lock-lifecycle) | `id`, `other_id`, `other_type` | the travel lock of the player on a target ends |
| [`OnCombatLockStart`](#lock-lifecycle) | `id`, `other_id`, `other_type` | the player gets a combat lock on a target |
| [`OnCombatLockEnd`](#lock-lifecycle) | `id`, `other_id`, `other_type` | the combat lock of the player on a target ends |
| [`OnComponentLock`](#lock-lifecycle) | `id`, `other_id`, `other_type`, `section` | the player selects a section of the combat target |
| [`OnDocked`](#docking-lifecycle) | `id`, `type`, `other_id`, `other_type` | two ships, or a ship and a station, dock |
| [`OnUndocked`](#docking-lifecycle) | `id`, `type`, `other_id`, `other_type` | a dock ends, for each reason |
| [`OnHelmTaken`](#docking-lifecycle) | `id`, `type`, `other_id`, `other_type` | the player takes the helm of two docked ships |
| [`OnHelmReleased`](#docking-lifecycle) | `id`, `type`, `other_id`, `other_type` | the player returns the helm and stays docked |
| [`OnShipOrderComplete`](#onshipordercomplete) | `order`, `kind`, `id`, `type` | a ship completes a helm order |
| [`OnShipOrderInterrupted`](#onshiporderinterrupted) | `order`, `kind`, `id`, `type` | an AI ship interrupts its order to fight |
| [`OnShipOrderResumed`](#onshiporderresumed) | `order`, `kind`, `id`, `type` | an AI ship continues an interrupted order |
| [`OnShipOrderCanceled`](#onshipordercanceled) | `order`, `kind`, `id`, `type` | an order that is not complete is cancelled or replaced |
| [`OnShipOrderFailed`](#onshiporderfailed) | `order`, `kind`, `id`, `type` | a ship can no longer complete its order |
| [`OnMined`](#hold-events) | `id`, `other_id`, `other_type`, `asteroid`, `count` | a pulse of a mining beam removes material from an asteroid |
| [`OnMiningMissed`](#hold-events) | `id`, `type` | a pulse of a mining beam does not reach an asteroid |
| [`OnPickedUp`](#hold-events) | `id`, `type`, `canister`, `item`, `count` | a cargo intake puts items from a canister into the cargo |
| [`OnJettisoned`](#hold-events) | `id`, `type`, `canister`, `item`, `count` | a cargo intake drops a canister with items |
| [`OnTraded`](#hold-events) | `id`, `other_id`, `other_type`, `trade`, `item`, `count`, `price_cr` | the player buys or sells items while docked |
| [`OnCreditsChanged`](#hold-events) | `id`, `type`, `previous_cr`, `current_cr`, `delta_cr`, `cause` | the credits of a ship change |
| [`OnRepaired`](#hold-events) | `id`, `type`, `section`, `item`, `count` | a repair from the Hull tab ends and has used at least one plate |
| [`OnItemUsed`](#hold-events) | `id`, `type`, `item` | a ship uses an item, and the effect of the item starts |
| [`OnRebuilt`](#hold-events) | `id`, `type`, `section`, `parts`, `price_cr` | a docked station rebuilds a lost section from the Hull tab, or an SOS rescue rebuilds one |
| [`OnAdded`](#hold-events) | `id`, `type`, `section`, `part`, `at`, `point`, `parts`, `price_cr` | a docked station adds a section from the Hull tab |
| [`OnEscortHired`](#hold-events) | `id`, `type`, `escort`, `hull`, `price_cr` | the player hires an escort in the Ships tab, or a hired escort is paid for its next shift |
| [`OnStationBought`](#hold-events) | `id`, `type`, `station`, `price_cr` | the player buys the docked station in the Stations tab |
| [`OnStripped`](#hold-events) | `id`, `type`, `hull`, `section`, `parts` | Strip in the Inventory tab removes a section of a docked wreck, or the player deletes a section of the ship in the Hull tab. It fires one time for each section |
| [`OnStored`](#hold-events) | `id`, `other_id`, `other_type`, `item`, `count` | the player puts items into the storage of a docked station |
| [`OnWithdrawn`](#hold-events) | `id`, `other_id`, `other_type`, `item`, `count` | the player takes items from the storage of a docked station. This includes Take all and Strip at a derelict station |
| [`OnTaken`](#hold-events) | `id`, `other_id`, `other_type`, `item`, `count` | the player takes items from a docked derelict or neutralized ship |
| [`OnGiven`](#hold-events) | `id`, `other_id`, `other_type`, `item`, `count` | the player gives items to a docked ship |
| [`OnCrafted`](#hold-events) | `id`, `type`, `recipe`, `count` | the player crafts one or more batches of a recipe |
| [`OnReloaded`](#hold-events) | `id`, `type`, `section`, `count` | a weapon of the player's ship reloads |
| [`OnJobAccepted`](#onjobaccepted) | `id`, `kind`, `station`, `reward_cr`, `post_key` | the player accepts a job from a station in the Jobs tab |
| [`OnJobDone`](#onjobdone) | `id`, `kind`, `station`, `reward_cr`, `post_key` | the work of an accepted job is done, and the player can hand it in |
| [`OnJobHandedIn`](#onjobhandedin) | `id`, `kind`, `station`, `reward_cr`, `post_key`, `other_id` | the player hands in a job in the Jobs tab and gets the reward |
| [`OnJobDropped`](#onjobdropped) | `id`, `kind`, `station`, `reward_cr`, `post_key`, `cause` | an accepted job ends without a hand-in. `cause` is `Lost` or `Abandoned` |
| [`OnGoalStepDone`](#goal-events) | `step`, `reward_cr` | the current step of the start role goal is done, and the player can hand it in |
| [`OnGoalStepHandedIn`](#goal-events) | `step`, `reward_cr` | the player hands in the current goal step in the Jobs tab and gets the reward |
| [`OnRelationChanged`](#onrelationchanged) | `civilization`, `from`, `to` | the relation of a civilization with the player changes |
| [`OnSectorEntered`](#onsectorentered) | `sector`, `x`, `y`, `z`, `from` | the player flies into another sector of a generated world |
| [`OnSectionBound`](#ship-and-station-events) | `id`, `type`, `section`, `count` | the player changes the keys of a section in the Hull tab |
| [`OnControlSwitched`](#ship-and-station-events) | `id`, `type`, `other_id`, `other_type` | the player switches to another ship or station |
| [`OnRefurbished`](#ship-and-station-events) | `id`, `type`, `other_id`, `other_type` | the player completes Refurbish on a docked wreck |
| [`OnResearched`](#ship-and-station-events) | `node` | the player completes a research node or one level of it |
| [`OnStationOrder`](#ship-and-station-events) | `id`, `order` | the player changes a setting of an owned station |
| [`OnFleetOrder`](#ship-and-station-events) | `id`, `order` | the player gives an order to a ship of the fleet |
| [`OnInterfaceOpened`](#oninterfaceopened) | - | the player opens the interface during flight |

An `Entity` filter can compare these fields: `id` and `type` are the main object of the event, and `other_id` and `other_type` are the second
object. The description of each event says which object this is. Some events have other fields and filters:

- `OnTimerEnd` has `key`. Use a `Timer` filter.
- `OnCinematicFinished` and `OnCinematicSkipped` have `cinematic`. Use a [`Cinematic`](../filters/#cinematic) filter.
- `OnOutcome` has `victory`. Use an [`Expression`](../filters/#expression) filter.
- The five ship order events have `order` and `kind`. Use a [`ShipOrder`](../filters/#shiporder) filter. They also have the `id` and the `type` of
  the ship. All five have the same fields, so you can use the same filter for each of them.

If a filter uses a field that the event does not have, the filter does not pass. For example, a filter with `other_id` on `OnDestroyed` cannot pass.

## OnStart

Fires one time, immediately after the scenario loads and all its handlers exist. It has no fields. Use it to spawn the objects and lights, to set the
variables and to post the first objective.

```nova
on OnStart {
  variable_set(key = "beat", expression = term(factor(literal(number(0)))))
  // ... spawns, lights, first objective ...
}
```

<details class="explain">
<summary>Show explanation</summary>

An `Entity` filter does not pass on `OnStart`, because the event has no fields. Set all variables here that your expression filters use. A filter with a
variable that is not set [does not pass](../filters/#traps-for-the-unwary).

The objects spawn during the next frames. Until all of them exist, the LOADING panel stays visible, the scenario clock does not run, and no other handler
runs. At the first `OnUpdate`, all objects from `OnStart` exist, so a filter that counts objects gets the correct number.

</details>

## OnResume

Fires one time when a saved world loads, in place of `OnStart`. It has no fields. The game has then already restored the variables, objectives, story log,
readouts, running timers and markers. The save also stores the id of each `once` handler that has run, so these handlers do not run again.

Only a scenario with `world = generated(seed = none)` can be saved. Lint requires that its `OnResume` spawns exactly one player ship. Spawn the same ship and
lights in `OnStart` and `OnResume`. Set the variables and post the first objective only in `OnStart`, because the save restores them.

```nova
on OnResume once resume {
  // ... the same player spawn and lights as OnStart ...
}
```

<details class="explain">
<summary>Show explanation</summary>

The save contains the state of the player ship, but it does not spawn the ship. `OnResume` spawns the ship, and the game then applies the saved state. The open
world loads around this ship. A `VariableSet` action here replaces the saved value. An `Objective` action here can post an objective that the save already contains.

Lint reports a warning for `OnResume` in a scenario that cannot be saved, because the event does not fire there.

</details>

## OnUpdate

Fires in each frame while the scenario runs and after all its objects exist. It does not fire in the pause menu or behind the outcome screen. It has no fields. A
handler without a filter runs its actions in each frame, so always add a filter.

<details class="explain">
<summary>Show explanation</summary>

In each frame, the game does this in a fixed order: it advances the scenario clock, updates the queries and watched variables, fires the timers that ended, and then
fires `OnUpdate`. All filters in a frame use the same query values.

Use this event for actions at a time or at a count. Add an `Expression` filter. Add [`once`](../scenarios/#once---a-beat-that-happens-one-time) if the handler must run
only one time:

```nova
on OnUpdate once ten_seconds {
  filter expression(
    greater_than(term(factor(name("scenario_elapsed"))), term(factor(literal(number(10))))),
  )
  narrative_cue(speaker = "Control", text = "Ten seconds elapsed.")
}
```

For a handler that repeats, omit `once <id>` and let its actions reset the condition. See the [recipes](../expressions/#recipes).

</details>

## OnTimerEnd

Fires one time when a scenario timer ends. The field `key` is the key of the timer. Use a [`Timer`](../filters/#timer) filter to compare it.

```nova
on OnTimerEnd {
  filter timer(key = "briefing_delay")
  narrative_cue(speaker = "Control", text = "Proceed.")
}
```

<details class="explain">
<summary>Show explanation</summary>

This event fires before the `OnUpdate` of the same frame.

Start or restart a timer with [`TimerStart`](../actions/#timerstart). Cancel it with [`TimerCancel`](../actions/#timercancel). Timers do not run while the game is paused.
The game removes them at a Retry and at the end of the scenario.

</details>

## OnActionRefused

Fires each time the game refuses an action while the scenario runs. The action then changes nothing, and the game writes an error to the log.

| field | type | value |
|---|---|---|
| `action` | text | the name of the action: `GrantCredits`, `GiveItems`, `TakeItems`, `PostJob` or `SetRelation` |
| `id` | text | the id in the action. If the action uses `$id` or `$other_id`, it is the id from the event |
| `reason` | text | the reason: `insufficient_credits`, `credit_overflow`, `hold_full`, `short_items`, `unknown_ship`, `unknown_station`, `no_job_board`, `duplicate_job`, `unknown_body` or `no_civilization` |

```nova
on OnActionRefused {
  filter expression(
    equal(
      term(factor(event("reason"))),
      term(factor(literal(string("insufficient_credits")))),
    ),
  )
  narrative_cue(speaker = "Dockmaster", text = "Come back with the fee.")
}
```

<details class="explain">
<summary>Show explanation</summary>

Only these actions fire this event:
[`GrantCredits`](../actions/#grantcredits),
[`GiveItems`](../actions/#giveitems),
[`TakeItems`](../actions/#takeitems),
[`PostJob`](../actions/#postjob) and
[`SetRelation`](../actions/#setrelation). An [`Entity`](../filters/#entity) filter can compare the `id`. Lint reports an error for an id that no action spawns, so such an
action cannot run.

</details>

<a id="cinematic-endings"></a>
## Events at the end of a cinematic

Two events fire when a [`Cinematic`](../actions/#cinematic) ends. Put the actions for the end of the cinematic into handlers for these events. The field `cinematic` is the key of the
cinematic. Use a [`Cinematic`](../filters/#cinematic) filter to compare it.

```nova
// Every path out: give back what the scene took.
on OnCinematicFinished {
  filter cinematic(key = "strike_approach")
  release_camera(())
  resume_player_control(())
}

// Only the skip: what the beats that never played would have left behind.
on OnCinematicSkipped {
  filter cinematic(key = "strike_approach")
  despawn_scenario_object(id = "warship")
  variable_set(key = "beat", expression = term(factor(literal(number(6)))))
}
```

<details class="explain">
<summary>Show explanation</summary>

`OnCinematicFinished` fires each time a cinematic ends: after its last step, after a skip by the player, after a [`CancelCinematic`](../actions/#cancelcinematic) action, or when a step
reaches its time limit. Use it to set the state that the scenario needs after the cinematic.

`OnCinematicSkipped` fires only when the player skips the cinematic, immediately before `OnCinematicFinished`. Use it for the results of the steps that did not run. For example, spawn, move or
remove their objects and set their variables. Do not add dialogue, sounds or camera actions here.

A cinematic with steps that change the scenario needs this handler. Without it, the player cannot skip the cinematic, and lint reports a warning. See
[`Cinematic`](../actions/#cinematic) for the rule.

Always use a filter with the key. Without it, the handler runs for each cinematic in the scenario. If the filter names a key that no cinematic uses, lint reports an error and the game does not load the
scenario.

</details>

## OnOutcome

Fires one time, when the VICTORY or DEFEAT screen of an [`Outcome`](../actions/#outcome) appears. Use it to play a cinematic behind the screen. The field
`victory` is `true` for a victory and `false` for a defeat.

```nova
on OnOutcome {
  filter expression(
    equal(term(factor(event("victory"))), term(factor(literal(boolean(true))))),
  )
  cinematic(
    key = "fly_past",
    skippable = false,
    steps = [
      {
        after = 0,
        actions = [
          set_camera_anchor(
            anchor = "station",
            offset = (300, 60, -200),
            frame = world,
            look_at = object("player_ship"),
          ),
        ],
      },
      { after = 6, actions = [] },
    ],
  )
}
```

<details class="explain">
<summary>Show explanation</summary>

Without a handler for `OnOutcome`, the game stops on its last frame when the screen appears. With a handler, the game continues behind the screen while a cinematic of
this handler plays. It stops when the last of these cinematics ends. If the handler starts no cinematic, or its filters do not pass, the game stops immediately.

- The player cannot skip a cinematic that starts here, also with `skippable = true`. No skip message appears.
- The buttons of the screen work during the cinematic. The player can select Continue or Retry at each moment, so do not put changes here that the next scenario needs.
- The player cannot control the ship.
- A cinematic ends when its last step runs. End it with an empty step whose `after` is the time that the last camera view stays.
- Do not release the camera at the end. The game stops on the last camera view.
- Start the cinematic directly in this handler. A `Sequence` alone does not keep the game running.

`OnOutcome` does not fire if a [`NextScenario`](../actions/#nextscenario) with `linger = false` replaces the screen.

</details>

<a id="ship-order-lifecycle"></a>
## Ship order events

The five events below report the state of a [helm order](../actions/#helm-orders). All five have the same fields:

- `order` is the key of the order from the action.
- `kind` is the type of the order: `Move`, `Align`, `Stop`, `Patrol` or `Orbit`.
- `id` and `type` are the ship.

Use a [`ShipOrder`](../filters/#shiporder) filter or an `Entity` filter.

```nova
on OnShipOrderComplete {
  filter ship_order(order = "close_the_gap")
  force_railgun_fire(ship = "warship", section = "spinal")
}
```

<details class="explain">
<summary>Show explanation</summary>

If the game refuses an order, none of these events fires. The reasons are an unknown ship id, a ship of the player, a patrol route without waypoints, or a tolerance that is not possible. Lint reports
these errors before the scenario runs.

You can use the same key again. A new order with this key fires the events again.

</details>

## OnShipOrderComplete

Fires one time when a ship completes an order.

<details class="explain">
<summary>Show explanation</summary>

Each order is complete at another point:

- [`MoveShipTo`](../actions/#moveshipto) is complete when the ship is inside the standoff distance, and [`StopShip`](../actions/#stopship) when the ship has stopped.
- [`ForceAlign`](../actions/#forcealign) is complete when the ship points at the target within the tolerance and stays there.
- [`PatrolShip`](../actions/#patrolship) is complete at the end of its route, when the ship is back at the start.
- [`OrbitShip`](../actions/#orbitship) is complete when the ship has reached a stable orbit.

After `Move`, `Stop` and `Patrol`, the order releases the helm. After `Align` and `Orbit`, the ship continues to hold its direction or orbit until it gets another order.

</details>

## OnShipOrderInterrupted

Fires when an AI ship interrupts its order to fight. The ship must have an AI controller and an `order_interruption` value that permits this. See [Spaceship](../objects/#spaceship). By default,
an AI ship does not interrupt its orders.

```nova
on OnShipOrderInterrupted {
  filter ship_order(ship = "picket")
  narrative_cue(speaker = "Picket", text = "Contact. Breaking off.")
}
```

<details class="explain">
<summary>Show explanation</summary>

The game keeps the order, its key and the position in the route. The AI then flies the ship and fights. After the fight, the ship continues the order from this position. See
[`OnShipOrderResumed`](#onshiporderresumed).

A handler for `OnShipOrderComplete` waits until the ship has completed the order after the interruption.

</details>

## OnShipOrderResumed

Fires when an AI ship continues an interrupted order. Its `order_interruption` value sets when this happens: when the enemy is gone, or when the ship takes no more damage.

<details class="explain">
<summary>Show explanation</summary>

This event follows [`OnShipOrderInterrupted`](#onshiporderinterrupted). Both events can fire several times for one order. The ship continues the route from the position at which it stopped.

</details>

## OnShipOrderCanceled

Fires when an order that is not complete is cancelled by [`ClearShipOrder`](../actions/#clearshiporder) or replaced by another helm order.

<details class="explain">
<summary>Show explanation</summary>

A cancelled order does not fire `OnShipOrderComplete`. Use this event to remove a readout or to tell the player that the order was cancelled.

The event does not fire for an order that is already complete or has failed. For example, `ClearShipOrder` on a ship that holds a completed [`ForceAlign`](../actions/#forcealign) does not fire it.

</details>

## OnShipOrderFailed

Fires when a ship can no longer complete its order. The ship has lost its flight computer or the thrusters that the order needs. For [`OrbitShip`](../actions/#orbitship), it also fires if the target is not
exactly one loaded gravity well, or if the ship loses the well or cannot orbit it before the orbit is stable.

<details class="explain">
<summary>Show explanation</summary>

Use this event when a `Sequence` step waits for an order. Without it, the step can wait forever for a ship that cannot complete the order.

For a ship that is destroyed, use [`OnDestroyed`](#ondestroyed) or [`OnDefeated`](#ondefeated). `OnShipOrderFailed` is for a ship that still exists and cannot complete the order.

Weapon actions do not fire order events. The shot fires its own events, such as `OnDamage`.

</details>

## OnDefeated

Fires one time when a ship is neutralized, or when it is destroyed without being neutralized first. The fields `id` and `type` are the defeated ship. Use it for objectives to defeat a ship, if it does not matter
whether a wreck remains.

```nova
on OnDefeated {
  filter entity(id = "raider")
}
```

<details class="explain">
<summary>Show explanation</summary>

The events fire in this order:

- The ship is neutralized: `OnDefeated`, then `OnNeutralized`.
- The ship is destroyed directly: `OnDefeated`, then `OnDestroyed`.
- A neutralized ship is destroyed later: only `OnDestroyed`.

None of these events fires when a scenario removes a ship, when the scenario ends, or when the game removes a ship at the world boundary.

</details>

## OnDamage

<!-- Fired by `aggregate_ship_health` in
     crates/nova_ship/src/sections/integrity.rs; short filter:
     crates/nova_lang/src/compile.rs `hp_fraction_comparison`. -->

Fires each time a hit reduces the HP of a ship. The fields are `id` and `type` of the damaged ship and `hp_fraction`, the share of its HP that is left. The value 1 is a ship without damage, and 0.5 is half of the HP. The
event does not contain the attacker.

```nova
on OnDamage once raider_breaks {
  filter entity(id = "raider"), expr(hp_fraction < 0.5)
  destroy_ship(id = "raider")
}
```

<details class="explain">
<summary>Show explanation</summary>

`expr(...)` is a short filter that works only for this event. It compares `hp_fraction` with a number from 0 to 1. You can use `<`, `<=`, `>`, `>=`, `==` or `!=`. In an
[`expression` filter](../filters/#expression), write `event("hp_fraction")`.

The event fires many times during a fight. Add `once` if the handler must run only one time. The event does not fire for a station or for a ship that is already breaking apart. You can also use it in a
[world rule](../items-recipes-rules/#rules-that-run-scenario-actions).

</details>

## OnDestroyed

Fires when a scenario object is destroyed, such as an asteroid or a ship. The fields `id` and `type` are the destroyed object. `controlled` is true if the player controlled the object at this time. The event has no
`other_id`.

The player can use Switch to control another ship or station, and the ids do not change. To find the loss of the player's ship, use the field `controlled`:

```nova
on OnDestroyed once player_lost {
  filter expression(equal(term(factor(event("controlled"))), term(factor(literal(boolean(true))))))
  outcome(kind = defeat, message = "Your ship was destroyed.")
}
```

```nova
on OnDestroyed {
  filter entity(type = "asteroid")
}
```

<details class="explain">
<summary>Show explanation</summary>

The values of `type` are `"anchor"`, `"asteroid"`, `"planet"`, `"spaceship"`, `"living_station"`, `"derelict_station"`, `"beacon"` and `"light"`. See [Scenario objects](../objects/).

</details>

## OnNeutralized

Fires when damage leaves a ship with no working weapon and no working thruster. The ship stays in the world. The fields `id` and `type` are the neutralized ship. The event has no `other_id`.

```nova
on OnNeutralized {
  filter entity(id = "derelict_gunship")
  objective_complete(id = "disarm_gunship")
  narrative_cue(speaker = "Control", text = "Guns down. The wreck is yours.")
}
```

<details class="explain">
<summary>Show explanation</summary>

An armed AI ship that loses all its weapons flees until its thrusters are destroyed too. A ship that spawns without thrusters is neutralized when it loses its last weapon. A ship that spawns without weapons is neutralized when it loses its last thruster. The loss of the flight computer does not neutralize a ship. The ship still exists, so `OnDestroyed` does not fire. To react to neutralization and to destruction, use `OnDefeated`.

An AI ship stays neutralized. The player's ship can recover after a repair, a rebuild or an SOS rescue. Enemies then attack it again. If it is neutralized again, `OnNeutralized` fires again.

Use `OnNeutralized` only if the wreck must still exist. Use `OnDefeated` for all other defeats.

</details>

## OnPointDefenseBlocked

<!-- Fired by `report_point_defense_block` in
     crates/nova_ship/src/input/point_defense/assignment.rs. -->

Fires when a torpedo comes at a ship and no turret of its point defense can aim at it. The hull of the ship is in the way. The fields `id` and `type` are the ship that the torpedo comes at. Use it to tell the player to turn the ship:

```nova
on OnPointDefenseBlocked once no_clear_shot {
  filter entity(id = "player_spaceship")
  narrative_cue(speaker = "WICK", text = "The PDC has no clear shot. Roll the ship!")
}
```

<details class="explain">
<summary>Show explanation</summary>

The game looks at the torpedo that arrives first. A torpedo that is aimed at the ship counts at any distance, so the player has time to turn. The turrets still fire only up to 1,500 m. The event fires when the block lasts half a second. It fires again only after a turret could aim at the first torpedo or no torpedo came at the ship.

The event does not fire if a turn of the ship cannot help:

- The player holds all the turrets: the weapons are raised or a combat lock is on, and each turret has a key.
- The [capability](../objects/#capabilities) `point_defense_enabled` is `false`.
- The ship has no working turret, or its turrets have no ammunition.

To know when the attack is over, read the query [`incoming_torpedoes`](../expressions/#queries-and-watched-variables).

</details>

## OnEnter

Fires when an object enters a trigger area. A ship with many sections fires the event one time, when its first collider touches the area. The field `id` is the area. The fields `other_id` and `other_type` are the object
that enters.

Filter for one area and one ship:

```nova
on OnEnter {
  filter entity(id = "safe_zone", other_id = "player_spaceship")
}
```

<details class="explain">
<summary>Show explanation</summary>

A trigger area comes from a [`CreateScenarioArea`](../actions/#createscenarioarea) action or from a [`Beacon`](../objects/#beacon) with `area_radius`. The event reports the id of the action or of the beacon.

To accept each ship, filter for the type:

```nova
on OnEnter {
  filter entity(id = "repair_zone", other_type = ship)
}
```

Rules:

- The object must be a scenario object with an id and a type.
- If you create an area around an object, `OnEnter` also fires for this object.
- The event fires only at the entry. If a filter on a variable does not pass at this time, the event does not fire again when the variable changes later. Create the area after the condition is true, or store the entry in a
  variable and check this variable in `OnUpdate`.

</details>

## OnExit

Fires when an object leaves a trigger area, after its last collider has left. The fields are the same as for `OnEnter`.

```nova
on OnExit {
  filter entity(id = "repair_zone", other_id = "player_spaceship")
}
```

<details class="explain">
<summary>Show explanation</summary>

`OnExit` does not fire for an object that is removed or destroyed inside the area.

Use `other_type = ship` in place of `other_id` to accept each ship.

A generated world with a `bounds` block has an area with the id `bounds`. The game creates it before `OnStart`. See [World](../scenarios/#world). To run actions when the player leaves the bounds, use `OnExit` with
`entity(id = "bounds")`.

In a generated world, the object can be an asteroid or a derelict from the generator. Its id, such as `sector_n2_0_0_background_rock_3`, exists only while the game runs, so lint reports an error if you write it in a filter
or an action. Use the id from the event, as in [`objective_marker_attach(target_id = "$other_id", ..)`](../actions/#objectivemarkerattach).
There is one exception. A world with a fixed `seed` and a listed `extent` always has the same objects. You can write the id of an object in a listed cell in an entity filter and in the actions that accept `$id`. A new version of
the game can generate other objects, so check these ids after an update.

</details>

<a id="player-maneuver-completion"></a>
## Player maneuver events

`OnGotoComplete`, `OnStopComplete` and `OnMatchComplete` fire when the autopilot of the player completes a maneuver. They do not fire if the player cancels the maneuver, if the target disappears, or if the ship can no longer
continue. Orders for AI ships and scripted ships use [`OnShipOrderComplete`](#onshipordercomplete).

For `OnGotoStart`, `id` is the target, and `other_id` and `other_type` are the player ship. The event fires when the player starts a GOTO, and again when the GOTO changes to another target.

For `OnGotoComplete`, `id` is the target, and `other_id` and `other_type` are the player ship. The target still exists while the handler runs, so you can remove a temporary beacon here:

```nova
on OnGotoComplete once transit_reached {
  filter entity(id = "transit_mark", other_id = "cutter")
  objective_complete(id = "transit")
  despawn_scenario_object(id = "transit_mark")
}
```

For `OnStopComplete`, `id` and `type` are the player ship. The ship can still have a speed of up to 7.5 m/s in a direction in which its thrusters do not point. If the ship must be slower, also use a
[`Speed` query](../expressions/#queries-and-watched-variables):

```nova
on OnStopComplete once came_to_rest {
  filter entity(id = "cutter")
  objective_complete(id = "come_to_rest")
}
```

For `OnMatchComplete`, `id` is the target, and `other_id` and `other_type` are the player ship. The event fires when the ship has the same velocity as the target. It does not fire if the ship loses the target or has no RCS
propellant left.

For `OnAutopilotCanceled`, `id` and `type` are the player ship. The event fires when the autopilot ends and the maneuver is not complete: the player cancels it or uses a thruster, the target disappears, or the ship can no longer
continue. It does not fire when the player changes from one maneuver to another.

If a GOTO to a gravity well continues as an ORBIT, `OnGotoComplete` does not fire. Use the orbit events.

<a id="orbit-lifecycle"></a>
## Orbit events

Five events report the ORBIT maneuver: `OnOrbitStart`, `OnOrbitStable`, `OnOrbitLap`, `OnOrbitUnstable` and `OnOrbitEnd`. For all five, `id` is the gravity well, and `other_id` and `other_type` are the ship.

<details class="explain">
<summary>Show explanation</summary>

- `OnOrbitStart`: the ORBIT maneuver starts. The ship can still turn or fly toward the orbit.
- `OnOrbitStable`: the ship has reached the correct velocity for the orbit. The event fires again if the orbit becomes stable again.
- `OnOrbitLap`: the ship has completed one orbit in the planned direction. The event fires again after each further orbit.

  The count starts when the ship first reaches the orbit. The flight to the orbit does not count. A short correction or an unstable orbit does not reset the count. If the ship is away from the orbit for five seconds or more, the
  count of the current orbit starts again.
- `OnOrbitUnstable`: the velocity of the ship is no longer correct, and the ORBIT maneuver is still active.
- `OnOrbitEnd`: the ORBIT maneuver ends because the player cancels it or starts another maneuver, or because the ship can no longer fly, loses the gravity well or changes to another one. If the ship is destroyed, only
  `OnDestroyed` fires.

When the ship changes to another gravity well, `OnOrbitEnd` fires for the old one and then `OnOrbitStart` for the new one. When a stable orbit ends, `OnOrbitUnstable` does not fire.

This handler completes an objective after one orbit:

```nova
on OnOrbitLap once orbit_lap {
  filter entity(id = "planetoid", other_id = "player_spaceship")
  objective_complete(id = "orbit_once")
}
```

To require a stable orbit for eight seconds, use a timer:

```nova
on OnOrbitStable {
  filter entity(id = "planetoid", other_id = "player_spaceship")
  timer_start(key = "orbit_hold", seconds = term(factor(literal(number(8)))))
}

on OnOrbitUnstable {
  filter entity(id = "planetoid", other_id = "player_spaceship")
  timer_cancel(key = "orbit_hold")
}

on OnOrbitEnd {
  filter entity(id = "planetoid", other_id = "player_spaceship")
  timer_cancel(key = "orbit_hold")
}

on OnTimerEnd {
  filter timer(key = "orbit_hold")
  objective_complete(id = "hold_orbit")
}
```

</details>

<a id="lock-lifecycle"></a>
## Lock events

Four events report the locks of the player. `OnTravelLockStart` and `OnTravelLockEnd` report the travel lock (white). `OnCombatLockStart` and `OnCombatLockEnd` report the combat lock (red). For all four, `id` is the target,
and `other_id` and `other_type` are the player ship.

<details class="explain">
<summary>Show explanation</summary>

The events fire only when a lock starts or ends. The locks of AI ships do not fire events. If the player changes the target, the end event fires for the old target and then the start event for the new target.

```nova
on OnTravelLockStart {
  filter entity(id = "anchorage", other_id = "player_spaceship")
  variable_set(key = "surveyed", expression = term(factor(literal(number(1)))))
  // ... the survey beat ...
}

on OnTravelLockEnd {
  filter entity(id = "anchorage", other_id = "player_spaceship")
  // ... react to losing the survey target ...
}
```

To react to a lock on each target, omit `id`. Keep `other_id = "player_spaceship"` so that the filter checks the player ship.

`OnComponentLock` fires each time the player selects another section of the combat target. The field `id` is the target, `other_id` is the player ship, and `section` is the id of the section. You can use it to require a lock on a
special section, such as a thruster.

</details>

<a id="docking-lifecycle"></a>
## Docking events

`OnDocked` fires when two ships dock, and `OnUndocked` fires when they undock. For both events, `other_id` and `other_type` are the ship that started the docking, and `id` and `type` are its partner. You can use the same filter
for both events.

<details class="explain">
<summary>Show explanation</summary>

Only the player uses `DOCK`, so `other_id` is the player ship. The `type` of the partner is `living_station` for an active station, `derelict_station` for a derelict station, and `spaceship` for a ship. An active station that loses
its last turret also becomes a `derelict_station`. In a generated world you do not know the id of a station, so use the type:

```nova
on OnUndocked once left_station {
  filter entity(type = "living_station", other_id = "player")
  objective(id = "find_help", text = "Find another living station")
}
```

`OnDocked` fires as soon as the ships are connected. The animation of the docking tubes ends later.

`OnUndocked` fires for each reason: one of the ships uses DOCK again, a docking port is destroyed, or one of the ships is destroyed. The event does not contain the reason. Use `OnDestroyed` to find out if a ship was destroyed.

If both ships are removed at the same time, `OnUndocked` does not fire.

This example starts a delivery at the docking and continues it when the player undocks:

```nova
on OnDocked once contact_made {
  filter entity(id = "supply_tender", other_id = "player_spaceship")
  objective_complete(id = "make_contact")
  objective(id = "carry_cargo", text = "Objective: Run the cargo home")
}

on OnUndocked {
  filter entity(id = "supply_tender", other_id = "player_spaceship")
  variable_set(key = "cargo_aboard", expression = term(factor(literal(number(1)))))
}
```

To react to each docking of the player, omit `id` and keep `other_id`.

`OnHelmTaken` and `OnHelmReleased` fire when the player takes or returns the helm of two docked ships. The field `id` is the partner, and `other_id` is the player ship. When the player docks with a derelict, the player has the helm
immediately, so `OnHelmTaken` fires together with `OnDocked`. An active partner keeps the helm until the player takes it. If the player undocks while they have the helm, only `OnUndocked` fires. A Load fires neither event.

</details>

<a id="hold-events"></a>
## Cargo, credits and section events

Nineteen events report changes to the cargo, the credits and the sections of a ship. Each event fires one time for each change.

| event | `id` is | `other_id` is | extra fields |
|---|---|---|---|
| `OnMined` | the asteroid | the ship with the mining beam | `asteroid` (the `.nova` id of the asteroid), `count` (the corners of the cells that the pulse removed). It has no field `item` |
| `OnMiningMissed` | the ship with the mining beam | none | none |
| `OnPickedUp` | the ship that collected the items | none | `canister`, `item`, `count` |
| `OnJettisoned` | the ship that dropped the items | none | `canister`, `item`, `count` |
| `OnTraded` | the partner of the trade | the player's ship | `trade` (`Buy` or `Sell`, as seen by the player), `item`, `count`, `price_cr` |
| `OnCreditsChanged` | the ship with the changed credits | none | `previous_cr`, `current_cr`, `delta_cr` (positive or negative), `cause` (`Trade`, `Take`, `Rebuild`, `Add`, `EscortHire`, `StationBuy`, `JobReward`, `GoalReward`, `Ceasefire`, `Craft`, `Rescue`, `Scenario`, `Transfer` or `Cheat`). `Transfer` means that the player moved credits between two owned ships. The event fires for each of the two ships |
| `OnRepaired` | the repaired ship | none | `section` (the code in the Hull tab, such as `CTL-1`), `item`, `count` (the plates that the repair used). It fires one time when the repair is complete, stops or is cancelled, if it used at least one plate |
| `OnItemUsed` | the ship that used the item | none | `item` (the game takes one from the cargo) |
| `OnRebuilt` | the rebuilt ship | none | `section` (the code of the lost section, such as `PDC-1`), `parts` (all parts of the recipe with their counts; for an SOS rescue, only the parts from the cargo), `price_cr` (the work and the bought parts; for an SOS rescue, the share of this section in the price without the fee) |
| `OnAdded` | the ship with the new section | none | `section` (the code of the new section in the Hull tab, such as `PDC-3`), `part` (the id of the section prototype), `at` and `point` (the code of the section and the id of the socket to which it connects), `parts` (all parts of the recipe), `price_cr` (the work and the bought parts) |
| `OnEscortHired` | the ship that hired the escort | none | `escort` (the generated id of the escort), `hull` (its name), `price_cr` (the price for one shift) |
| `OnStationBought` | the ship that bought the station | none | `station` (the id of the station, such as `sector_0_n1_0_cluster_0_n1_0_station_0`), `price_cr` (two times the ask value of its sections, cargo and credits) |
| `OnStripped` | the ship that gets the parts | none | `hull` (the id of the wreck, or of the ship itself if the player deleted a section), `section` (the code of the removed section, such as `PDC-1`; Strip removes the docked port last), `parts` (all parts that the cargo got, with their counts) |
| `OnStored` | the station that got the items | the player's ship | `item`, `count` |
| `OnWithdrawn` | the station from which the items came, including Take all and Strip at a derelict station | the player's ship | `item`, `count` |
| `OnTaken` | the docked ship from which the items came | the player's ship | `item`, `count` |
| `OnGiven` | the docked ship that got the items | the player's ship | `item`, `count` |
| `OnCrafted` | the ship that crafted the items | none | `recipe` (the id of the recipe), `count` (the completed batches) |
| `OnReloaded` | the player's ship | none | `section` (the id of the weapon section), `count` (the reloaded rounds) |

<details class="explain">
<summary>Show explanation</summary>

For events with two objects, `other_id` is the ship that acted, and `id` is the other object, such as an asteroid, a trade partner or a station. For events with one object, `id` is the ship with the changed cargo or credits.

`OnMined` fires one time for each pulse that removes material, even if the asteroid gives no ore. The field `count` is the number of removed corners. The cargo table of a matching `OnAsteroidMined` rule runs one time for each corner. The
event has no field `item`, so a filter on `event.item` does not pass.

`OnMiningMissed` fires one time for each pulse that does not reach an asteroid. If the player holds the beam in the wrong direction, it fires again and again. Use `once` to react one time.

`OnItemUsed` fires when the player selects `Use` in the Inventory tab and the effect of the item starts. If the game refuses the use, the event does not fire and the ship keeps the item. This happens if the effect is already active, if there
is nothing to repair, or if the ship does not have the item.

`OnPickedUp` and `OnJettisoned` fire one time for each kind of item. A canister with two kinds of items fires two events with the same `canister`. If only a part of the items fits in the cargo, `count` is the number of collected items. The ship
can collect the other items later, and the event then has the same `canister`.

`OnTraded` fires one time for each confirmed trade. For example, a purchase of four rations is one event with the count 4.

`OnCreditsChanged` fires for these causes:

- `Trade`: one event for each of the two partners, in the same frame as `OnTraded`.
- `Take`: the player takes the credits of a wreck.
- `Rebuild` and `Add`: one event for the ship that pays and one for the station.
- `EscortHire`: one event for the player at each hire and at each renewal. No station gets the credits.
- `StationBuy`: one event for the player. The credits go to the civilization, so the credits of the station do not change.
- `Rescue`: one event for the player when a station answers the SOS call. It contains the complete price with the fee. Each `OnRebuilt` event of the rescue contains the share of its section without the fee. A refused call fires no event.
- `Scenario`: a [`GrantCredits`](../actions/#grantcredits) action.
- `Cheat`: the command `credits <target> add` or `credits <target> set`, after the player has enabled cheats.

The event does not fire if the credits do not change. For this reason, it does not fire for Switch, `OnStored`, `OnWithdrawn` or crafting. Crafting has no fee.

The actions [`GiveItems`](../actions/#giveitems) and [`TakeItems`](../actions/#takeitems) change the cargo of a ship or station and fire none of the events in this section.

Many of these events come from actions in the interface, such as trades, repairs, and hires. With **World in Tab** set to **Runs**, those events fire on the next simulation tick while the tab stays open. With **Stops**, they fire on the first tick after the tab closes. Do not write a handler that requires an interface event while the tab is still open. Intake and mining events fire on the frame the cargo changes.

This example has one objective each for a trade, for mining and for a repair:

```nova
on OnTraded once trade_done {
  filter entity(id = "example_tender", other_id = "player_spaceship")
  objective_complete(id = "prospect_trade")
}

on OnMined once mine_done {
  filter entity(id = "example_ore_rock", other_id = "player_spaceship")
  objective_complete(id = "prospect_mine")
}

on OnRepaired once repair_done {
  filter entity(id = "player_spaceship")
  objective_complete(id = "prospect_repair")
}
```

The scenario `example/prospect` in the example mod uses `OnMined`, `OnPickedUp`, `OnJettisoned`, `OnTraded`, `OnCreditsChanged` and `OnRepaired`.

</details>

## Job events

Four events report the state of a job in a generated world. The job comes from the job board of a station or from a [`PostJob`](../actions/#postjob) action. All four events have the same fields. `OnJobHandedIn` also has `other_id`, and
`OnJobDropped` also has `cause`.

A job from a ship in an [encounter](../mod-files/#encounters) fires none of these events. When the player gets its reward, [`OnCreditsChanged`](#hold-events) fires for the player's ship with the cause `JobReward`.

| field | type | description |
|---|---|---|
| `id` | text | the id of the job: `<station id>#<slot>.<posting>` for a job from the job board, and `<station id>#<key>` for a job from `PostJob` |
| `kind` | text | `Delivery`, `Salvage`, `Escort`, `Distress`, `Bounty` or `Supply`. The Jobs tab and the Map use the same names |
| `station` | text | the id of the station that posted the job. It is the part of `id` before `#` |
| `reward_cr` | number | the reward in credits |
| `post_key` | text | the `key` of the [`PostJob`](../actions/#postjob) action. It is empty for a job from the job board |
| `other_id` | text | only for `OnJobHandedIn`: the id of the ship that handed in the job and got the reward |
| `cause` | text | only for `OnJobDropped`: `Lost` or `Abandoned` |

| what happens to the job | events in order |
|---|---|
| the player accepts it, does the work and hands it in | `OnJobAccepted`, `OnJobDone`, `OnJobHandedIn` |
| the player accepts it, and then the hauler, the wreck, the caller or the station is lost | `OnJobAccepted`, `OnJobDropped` with `cause` `Lost` |
| the player accepts it and then selects Drop in the Jobs tab | `OnJobAccepted`, `OnJobDropped` with `cause` `Abandoned` |

Use [`event.<field>`](../expressions/#event-fields) to read a field:

```nova
on OnJobHandedIn {
  filter expression(equal(term(factor(event("kind"))), term(factor(literal(string("Escort"))))))
  variable_set(key = "last_escort_pay", expression = term(factor(event("reward_cr"))))
}
```

<details class="explain">
<summary>Show explanation</summary>

The `id` is the id of a job. An `Entity` filter on `id` compares this job id. The events have no field `type`.

Only a generated world has job boards. Lint reports an error if a scenario without a generated world uses one of these events.

A Load restores the jobs and does not fire these events again.

</details>

## OnJobAccepted

Fires when the player accepts a job in the Jobs tab. It does not fire if the station refuses.

```nova
on OnJobAccepted once first_contract {
  objective_complete(id = "first_contract")
}
```

## OnJobDone

Fires when the work of an accepted job is done. The player can then hand in the job at the station that posted it. For most jobs, the event fires one time. For `Salvage` and `Delivery`, it fires each time the ship has all items of the job. If the
items leave the cargo, the job is not done again until the ship has them.

| kind | done when |
|---|---|
| `Salvage` | the cargo contains the necessary number of items from the wreck. The ship can be docked or undocked |
| `Escort` | the hauler reaches its destination |
| `Distress` | the player docks with the ship that sent the call |
| `Bounty` | the target ship is neutralized or destroyed |
| `Supply` | the player docks with the ship that sent the call and has all items of the job in the cargo. The game then takes the items |
| `Delivery` | the cargo contains the necessary number of items |

## OnJobHandedIn

Fires when the player hands in a job in the Jobs tab, after the game has paid the reward. It does not fire if the station refuses. Before this event, [`OnCreditsChanged`](#hold-events) fires for the player's ship with the cause `JobReward`. The
credits of the station do not change.

The field `other_id` is the ship that handed in the job. It is empty if the ship has no id. It does not change if the player uses Switch later. To give this ship a bonus, use [`GrantCredits`](../actions/#grantcredits) with `$other_id`. To show a
message only after the bonus was paid, use a handler for the `OnCreditsChanged` event:

```nova
on OnJobHandedIn once bonus_paid {
  grant_credits(ship = "$other_id", amount = 50)
}

on OnCreditsChanged once bonus_noted {
  filter expression(equal(term(factor(event("cause"))), term(factor(literal(string("Scenario"))))))
  narrative_cue(speaker = "Station Control", text = "Bonus paid.")
}
```

## OnJobDropped

Fires when an accepted job ends without a hand-in. The station does not offer this job again.

| `cause` | reason |
|---|---|
| `Lost` | the station that posted the job was neutralized or destroyed. Before the job was done, this can also be the loss of its hauler, wreck or caller, or a hauler that could not continue its route |
| `Abandoned` | the player confirmed Drop in the Jobs tab |

## Goal events

Two events report the steps of the [start role goal](../start-roles/#the-goal) in a generated world. Both have the same fields:

| field | type | description |
|---|---|---|
| `step` | number | the number of the step in the goal. The first step is 1 |
| `reward_cr` | number | the reward of the step in credits |

`OnGoalStepDone` fires one time when the current step is done. It does not fire at a Load for a step that was already done. `OnGoalStepHandedIn` fires when the player hands in the step in the Jobs tab and gets the reward. The player can do this while
docked or in flight. In the next game tick, [`OnCreditsChanged`](#hold-events) fires for the player's ship with the cause `GoalReward`. If the next step is already done at this time, `OnGoalStepDone` fires for it immediately after the hand-in. Lint reports an error if a scenario with a `void(..)` world uses one of these events, because it has no start role.

## OnRelationChanged

Fires each time the relation of a civilization with the player changes in a generated world.

| field | type | description |
|---|---|---|
| `civilization` | text | the id of the civilization, `civ_<x>_<y>_<z>@<seed>`. A negative index has the form `n<abs>` |
| `from` | text | the old relation: `Ally`, `Neutral` or `Enemy` |
| `to` | text | the new relation. It is one step from `from`, except after a `SetRelation` action, which can set each relation |

| cause | change |
|---|---|
| the player neutralizes three ships of a civilization within one hour. The ships were not neutralized before | this civilization: one step down |
| the same cause, for a neighbour civilization that still exists | an Ally of the attacked civilization: one step down. An Enemy of it: one step up. Each change fires one event |
| the player hands in three jobs at the stations of a civilization | one step up |
| the player does not attack a civilization for two hours after it became an Enemy because of neutralized ships | `Enemy` to `Neutral` |
| the player buys a Ceasefire in the Factions tab | `Enemy` to `Neutral` |
| a [`SetRelation`](../actions/#setrelation) action with another relation | the relation from the action, one event |

```nova
on OnRelationChanged {
  filter expression(equal(term(factor(event("to"))), term(factor(literal(string("Enemy"))))))
  variable_set(key = "made_an_enemy", expression = term(factor(literal(boolean(true)))))
}
```

<details class="explain">
<summary>Show explanation</summary>

The event does not fire if the relation cannot change further. Examples are three more jobs for an Ally and three more neutralized ships of an Enemy.

The event also does not fire for a provocation. If the player shoots at a Neutral or Ally object, the ships of its civilization attack the player for fifteen minutes. The relation itself does not change.

The game generates the id of a civilization, so you cannot write it in a handler. Compare `event.civilization` with a value that you stored from an earlier event, or use only `event.from` and `event.to`.

A Load restores all relations and does not fire this event. Only a generated world has civilizations. In a `Void` world, lint reports an error for this event.

</details>

## OnSectorEntered

Fires each time the player's ship flies into another sector of a generated world. At the same time, the HUD shows `SECTOR (x, y, z)`.

| field | type | description |
|---|---|---|
| `sector` | text | the id of the new sector, `sector_<x>_<y>_<z>`. A negative index has the form `n<abs>` |
| `x`, `y`, `z` | number | the indices of the new sector |
| `from` | text | the id of the old sector |

```nova
on OnSectorEntered once went_east {
  filter expression(greater_than(term(factor(event("x"))), term(factor(literal(number(2))))))
  objective_complete(id = "go_east")
}
```

<details class="explain">
<summary>Show explanation</summary>

The event does not fire for the first sector after a New Game, a Load or a Retry.

The event has no field `id`, so an `Entity` filter does not pass. Use [`event.<field>`](../expressions/#event-fields) to read its fields.

Only a generated world has sectors. In a `Void` world, lint reports an error for this event.

</details>

## Ship and station events

Six events report what the player does with ships, stations and research.

| event | `id` is | `other_id` is | extra fields |
|---|---|---|---|
| `OnSectionBound` | the player's ship | none | `section` (the id of the section), `count` (the number of keys and buttons for this section after the change) |
| `OnControlSwitched` | the ship or station that the player controls now | the ship or station that the player controlled before | none |
| `OnRefurbished` | the wreck that is now a ship of the player | the ship that supplied the parts | none |
| `OnResearched` | none | none | `node` (the id of the research node) |
| `OnStationOrder` | the owned station | none | `order` (`Transfer`, `Keep`, `Ignore`, `Make`, `BuySlot`, `Assign`, `Job`, `Ore`, `Move` or `Release`) |
| `OnFleetOrder` | the fleet ship | none | `order` (`Follow` or `Hold`) |

`OnResearched`, `OnRefurbished`, `OnStationOrder` and `OnFleetOrder` need a generated world. Lint reports an error if you use them in a `Void` world. The order events do not fire if the game refuses the order.

```nova
on OnRefurbished once first_hull {
  objective_complete(id = "claim_the_wreck")
  objective(id = "switch_to_it", text = "Switch to your new ship")
}
```

## OnInterfaceOpened

Fires each time the player opens the interface during flight. It has no fields.

```nova
on OnInterfaceOpened once first_open {
  objective_complete(id = "take_a_job")
}
```

<details class="explain">
<summary>Show explanation</summary>

The event does not fire when the player closes a dialog and returns to the interface, or at a Load.

The save stores the id of a `once` handler that has run, so the handler does not run again after a Load. The open world uses this event to remove the **Take a job** message from the HUD when the player opens the interface for the first time.

</details>

<a id="dispatch-order-what-you-can-rely-on"></a>
## Order of events, handlers and actions

- The game handles the events of a frame in the order in which they fired. For each event, the handlers run in the order in which you wrote them. The actions of a handler also run in this order.
- An action changes variables immediately, so a later filter in the same frame uses the new value. Objects spawn and disappear together at the end of the frame. An `ObjectiveMarkerAttach` action after a `SpawnScenarioObject` action in the same
  handler finds the new object.
- The order of handlers for different events can change. Use variables if one handler must run after another.
- `OnTraded` and its two `OnCreditsChanged` events fire in the same tick, and `OnTraded` is first. The order of the two `OnCreditsChanged` events can change.
