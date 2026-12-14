# Events

Everything that can fire a handler. A handler's `name:` field names one of
the FIFTY-THREE event kinds below, written bare (they are unit variants):
`name: OnStart`, `name: OnEnter`, and so on. When the event fires, the
handler's [filters](../filters/) gate it and its [actions](../actions/) run.

A handler that describes a beat happening ONCE says
[`once: true`](../scenarios/#once-a-beat-that-happens-one-time) beside its
name, and the engine retires it the first time its filters pass. Every
repeating event below composes with it.

An event name also appears inside a
[`Sequence`](../actions/#sequence) step's `until` gate, where it names the
event a paced beat waits for. The filters that qualify it are the same ones.

The whole vocabulary at a glance:

| event | payload | fires when |
|---|---|---|
| [`OnStart`](#onstart) | none | once, right after the scenario loads |
| [`OnResume`](#onresume) | none | once, right after a saved world loads, instead of `OnStart` |
| [`OnUpdate`](#onupdate) | none | every frame while live, unpaused and fully spawned |
| [`OnTimerEnd`](#ontimerend) | `key` | a keyed scenario timer ends |
| [`OnActionRefused`](#onactionrefused) | `action`, `id`, `reason` | an action could not run at run time and changed nothing |
| [`OnCinematicFinished`](#cinematic-endings) | `cinematic` | a scene ends, by ANY path |
| [`OnCinematicSkipped`](#cinematic-endings) | `cinematic` | the player leaves a scene early |
| [`OnDefeated`](#ondefeated) | `id`, `type_name` | a ship is neutralized or directly destroyed |
| [`OnDestroyed`](#ondestroyed) | `id`, `type_name`, `controlled` | a scenario object is physically destroyed |
| [`OnNeutralized`](#onneutralized) | `id`, `type_name` | an armed ship loses ALL weapons, or the flight computer it had |
| [`OnEnter`](#onenter) | `id`, `other_id`, `other_type_name` | a body enters a trigger area |
| [`OnExit`](#onexit) | `id`, `other_id`, `other_type_name` | a body leaves a trigger area |
| [`OnGotoComplete`](#player-maneuver-completion) | `id`, `other_id`, `other_type_name` | the player's GOTO reaches its target and stops |
| [`OnStopComplete`](#player-maneuver-completion) | `id`, `type_name` | the player's STOP ends |
| [`OnOrbitStart`](#orbit-lifecycle) | `id`, `other_id`, `other_type_name` | an ORBIT maneuver starts |
| [`OnOrbitStable`](#orbit-lifecycle) | `id`, `other_id`, `other_type_name` | ORBIT enters stable station-keeping |
| [`OnOrbitLap`](#orbit-lifecycle) | `id`, `other_id`, `other_type_name` | one net revolution of the ring completes |
| [`OnOrbitUnstable`](#orbit-lifecycle) | `id`, `other_id`, `other_type_name` | stable station-keeping is lost |
| [`OnOrbitEnd`](#orbit-lifecycle) | `id`, `other_id`, `other_type_name` | a surviving ship ends ORBIT |
| [`OnTravelLockStart`](#lock-lifecycle) | `id`, `other_id`, `other_type_name` | the player's travel lock lands |
| [`OnTravelLockEnd`](#lock-lifecycle) | `id`, `other_id`, `other_type_name` | the player's travel lock leaves |
| [`OnCombatLockStart`](#lock-lifecycle) | `id`, `other_id`, `other_type_name` | the player's combat lock lands |
| [`OnCombatLockEnd`](#lock-lifecycle) | `id`, `other_id`, `other_type_name` | the player's combat lock leaves |
| [`OnDocked`](#docking-lifecycle) | `id`, `type_name`, `other_id`, `other_type_name` | two hulls clamp together |
| [`OnUndocked`](#docking-lifecycle) | `id`, `type_name`, `other_id`, `other_type_name` | a dock comes off, by any ending |
| [`OnShipOrderComplete`](#onshipordercomplete) | `order`, `kind`, `id`, `type_name` | a helm order reaches what it was told to reach |
| [`OnShipOrderInterrupted`](#onshiporderinterrupted) | `order`, `kind`, `id`, `type_name` | an AI ship breaks off its order to fight |
| [`OnShipOrderResumed`](#onshiporderresumed) | `order`, `kind`, `id`, `type_name` | that ship picks the same order back up |
| [`OnShipOrderCanceled`](#onshipordercanceled) | `order`, `kind`, `id`, `type_name` | an unfinished order is cleared or replaced |
| [`OnShipOrderFailed`](#onshiporderfailed) | `order`, `kind`, `id`, `type_name` | an order can no longer be flown |
| [`OnMined`](#hold-events) | `id`, `other_id`, `other_type_name`, `item` or `asteroid`, `count` | a mining pulse flips corners of a rock |
| [`OnPickedUp`](#hold-events) | `id`, `type_name`, `canister`, `item`, `count` | a cargo intake takes whole items of a canister stack into the cargo |
| [`OnJettisoned`](#hold-events) | `id`, `type_name`, `canister`, `item`, `count` | a cargo intake drops a stack out as a canister |
| [`OnTraded`](#hold-events) | `id`, `other_id`, `other_type_name`, `trade`, `item`, `count`, `price_cr` | the player buys or sells a stack across a dock |
| [`OnCreditsChanged`](#hold-events) | `id`, `type_name`, `previous_cr`, `current_cr`, `delta_cr`, `cause` | a ship's credits move |
| [`OnRepaired`](#hold-events) | `id`, `type_name`, `section`, `item`, `count` | a Hull pane repair job ends, having fitted plates on a section |
| [`OnItemUsed`](#hold-events) | `id`, `type_name`, `item` | a ship uses an item: the use takes it and starts its effect |
| [`OnRebuilt`](#hold-events) | `id`, `type_name`, `section`, `parts`, `price_cr` | the Hull pane rebuilds a lost section at a docked station, or an SOS rescue rebuilds one |
| [`OnAdded`](#hold-events) | `id`, `type_name`, `section`, `part`, `at`, `point`, `parts`, `price_cr` | the Hull pane adds a part at a free socket at a docked station |
| [`OnEscortHired`](#hold-events) | `id`, `type_name`, `escort`, `hull`, `price_cr` | the Ships pane hires a station worker into the fleet, or a hire renews and pays its next shift |
| [`OnStationBought`](#hold-events) | `id`, `type_name`, `station`, `price_cr` | the Stations pane buys the docked station from its civilization |
| [`OnStripped`](#hold-events) | `id`, `type_name`, `hull`, `section`, `parts` | an Inventory pane strip takes a section off a docked wreck, once per section, the berth port last; or a Hull pane delete takes a section off the ship itself |
| [`OnStored`](#hold-events) | `id`, `other_id`, `other_type_name`, `item`, `count` | the player stores a stack in a docked station's storage |
| [`OnWithdrawn`](#hold-events) | `id`, `other_id`, `other_type_name`, `item`, `count` | the player withdraws a stack from a docked station's storage, or Take all or Strip takes one from a dead station's |
| [`OnJobAccepted`](#onjobaccepted) | `id`, `kind`, `station`, `reward_cr`, `post_key` | the Jobs pane accepts a board offer; `id` is the job's id; a refused accept, a hail job and a Load fire none |
| [`OnJobDone`](#onjobdone) | `id`, `kind`, `station`, `reward_cr`, `post_key` | a held job's work in the world is finished and the job waits for its hand-in; a hail job and a Load fire none |
| [`OnJobHandedIn`](#onjobhandedin) | `id`, `kind`, `station`, `reward_cr`, `post_key`, `other_id` | the Jobs pane hands a held job in at its posting station and the reward is paid; a refused hand-in and a hail job fire none |
| [`OnJobDropped`](#onjobdropped) | `id`, `kind`, `station`, `reward_cr`, `post_key`, `cause` | a held job ends with no hand-in: `cause` is `Lost` (the world took it) or `Abandoned` (the Drop button); a hail job fires none |
| [`OnGoalStepDone`](#goal-events) | `step`, `reward_cr` | the start role goal's current step reads met and waits for its hand-in; a Load fires none |
| [`OnGoalStepHandedIn`](#goal-events) | `step`, `reward_cr` | the Jobs pane hands the current goal step in and its reward is paid |
| [`OnRelationChanged`](#onrelationchanged) | `civilization`, `from`, `to` | a civilization's relation with the player moves; a provocation and a Load fire none |
| [`OnSectorEntered`](#onsectorentered) | `sector`, `x`, `y`, `z`, `from` | the player crosses into another sector of a generated world; a New Game and a Load fire none |
| [`OnInterfaceOpened`](#oninterfaceopened) | - | the player opens the interface from flight; a return from a modal over it and a Load fire none |

Entity payload fields are what an `Entity` filter can match: `id` /
`type_name` name the event's SUBJECT, `other_id` / `other_type_name` its other
party. `OnTimerEnd` instead carries `key`, matched by a `Timer` filter; the two
cinematic endings carry `cinematic`, matched by a
[`Cinematic`](../filters/#cinematic) filter; and the five
ship-order events carry `order` / `kind` for a
[`ShipOrder`](../filters/#shiporder) filter beside the ship's own `id` /
`type_name` - the same four fields on all five, so one filter matches
whichever of them you hang it on. Which entity is which is per-event and listed below. A filter
field the event does not fill NEVER matches - `other_id` on an `OnDestroyed`
handler can never pass.

## OnStart

Fires exactly once, right after the scenario loads - after every handler
entity exists, so no handler can miss it. Carries no payload; this is where a
scenario seeds its world: spawns, lights, variable seeds, the first objective.

```ron
(
    name: OnStart,
    actions: [
        VariableSet((key: "beat", expression: Term(Factor(Literal(Number(0.0)))))),
        // ... spawns, lights, first objective ...
    ],
),
```

<details class="explain">
<summary>Show explanation</summary>

An `Entity` filter never matches `OnStart` (no payload). Seed every variable
your expression filters will read (they
[fail closed](../filters/#traps-for-the-unwary) on unset variables), and post
the first objective here.

Its spawns arrive over the next few frames, and the scenario is HELD until they
have: no other handler runs, the scenario clock does not tick, and the LOADING
panel stays up. So the first `OnUpdate` after `OnStart` already sees every
object `OnStart` asked for - a count gate cannot read a half-built world.

</details>

## OnResume

Fires exactly once, instead of `OnStart`, when a saved world loads. By then
the saved scenario state is already back: the variables, the objectives, the
story log, the readouts, the running timers and the generated marks. A `once`
handler that fired before the save is not rebuilt, so what it did is not
done twice. Carries no payload.

Only a scenario with `world: Generated((seed: None))` saves, and lint
requires its `OnResume` to spawn exactly one player ship. Hang the same
spawn list on both openings - the ship and the lights - and keep the seeds
and the first objective on `OnStart` alone: the save brings those back.

```ron
(
    name: OnResume,
    once: true,
    actions: [
        // ... the same player spawn and lights as OnStart ...
    ],
),
```

<details class="explain">
<summary>Show explanation</summary>

The save does not keep the player ship as a spawn: the open world streams
around the ship `OnResume` spawns, and the save's ship state lands on it
once it stands. A `VariableSet` here would overwrite the saved value, and an
`Objective` would post a second copy of one the save already lists.

`OnResume` on a scenario that cannot be saved is a lint warning: it never
fires there.

</details>

## OnUpdate

Fires every frame while the scenario is live and UNPAUSED (frozen behind the
pause menu and the outcome overlay) and every object it asked for exists.
Carries no payload - and an unfiltered `OnUpdate` handler runs its actions
EVERY frame, so always gate it.

<details class="explain">
<summary>Show explanation</summary>

The chain order is guaranteed: the scenario clock ticks, typed queries and
watches update, ended timers fire, then `OnUpdate` fires. Query-backed gates
see one coherent frame snapshot.

This is the workhorse for clock-driven beats and count thresholds that must
not depend on handler order. Gate it with `Expression` filters, and add
[`once: true`](../scenarios/#once-a-beat-that-happens-one-time) when the beat
happens one time - then the only filter left is the one about the game:

```ron
(
    name: OnUpdate,
    once: true,
    filters: [
        Expression((GreaterThan(
            Term(Factor(Name("scenario_elapsed"))),
            Term(Factor(Literal(Number(10.0)))),
        ))),
    ],
    actions: [
        NarrativeCue((
            speaker: "Control",
            text: "Ten seconds elapsed.",
        )),
    ],
),
```

A beat that genuinely repeats leaves `once` off and re-arms itself in its own
actions - see the [recipes](../expressions/#recipes).

</details>

## OnTimerEnd

Fires exactly once when a keyed scenario timer reaches its deadline. Payload:
`key` is the scenario-local timer key - match it with a
[`Timer`](../filters/#timer) filter.

```ron
(
    name: OnTimerEnd,
    filters: [Timer((key: "briefing_delay"))],
    actions: [NarrativeCue((speaker: "Control", text: "Proceed."))],
),
```

<details class="explain">
<summary>Show explanation</summary>

Timer-end events queue before that frame's `OnUpdate` pulse.

Start or restart the delay with [`TimerStart`](../actions/#timerstart). Cancel
it with [`TimerCancel`](../actions/#timercancel). Timers use live, unpaused
scenario time and clear on retry or teardown.

</details>

## OnActionRefused

Fires once each time an action refuses to run at run time. A refused action
changes nothing and writes an error to the log.

| field | type | value |
|---|---|---|
| `action` | text | the action's RON name: `GrantCredits`, `GiveItems`, `TakeItems`, `PostJob`, `SetRelation` |
| `id` | text | the id the action targeted; for a binding, the id it read from the event |
| `reason` | text | why, as a stable word: `insufficient_credits`, `credit_overflow`, `hold_full`, `short_items`, `unknown_ship`, `unknown_station`, `no_job_board`, `duplicate_job`, `unknown_body`, `no_civilization` |

```ron
(
    name: OnActionRefused,
    filters: [
        Expression((Equal(
            Term(Factor(Event("reason"))),
            Term(Factor(Literal(String("insufficient_credits")))),
        ))),
    ],
    actions: [NarrativeCue((speaker: "Dockmaster", text: "Come back with the fee."))],
),
```

<details class="explain">
<summary>Show explanation</summary>

Only the actions that list refusal reasons raise it; today those are
[`GrantCredits`](../actions/#grantcredits),
[`GiveItems`](../actions/#giveitems),
[`TakeItems`](../actions/#takeitems),
[`PostJob`](../actions/#postjob) and
[`SetRelation`](../actions/#setrelation). `id` is the id as authored, so
an [`Entity`](../filters/#entity) filter on `id` matches it. Lint catches
what it can before the run: an id nothing spawns never reaches this event.

</details>

## Cinematic endings

A [`Cinematic`](../actions/#cinematic) does not carry an on-finish action list.
It REPORTS its ending, and the handlers that answer live beside it. Payload:
`cinematic` is the scene's authored key - match it with a
[`Cinematic`](../filters/#cinematic) filter.

```ron
// Every path out: give back what the scene took.
(
    name: OnCinematicFinished,
    filters: [Cinematic((key: "strike_approach"))],
    actions: [
        ReleaseCamera(()),
        ResumePlayerControl(()),
    ],
),
// Only the skip: what the beats that never played would have left behind.
(
    name: OnCinematicSkipped,
    filters: [Cinematic((key: "strike_approach"))],
    actions: [
        DespawnScenarioObject((target_id: "warship")),
        VariableSet((key: "beat", expression: Term(Factor(Literal(Number(6.0)))))),
    ],
),
```

<details class="explain">
<summary>Show explanation</summary>

`OnCinematicFinished` fires on EVERY way out of the scene - its last beat ran,
the player skipped it, a [`CancelCinematic`](../actions/#cancelcinematic)
stopped it, or one of its steps blew its deadline. Author the post-state there,
once, and no path can forget it.

`OnCinematicSkipped` fires FIRST on a skip, immediately before that scene's
`OnCinematicFinished`. It carries only the catch-up: the actors the unplayed
beats would have spawned, moved or destroyed, and the variables they would have
latched. It is not a second copy of the scene - a skip means the player asked
not to watch, so nothing presentational belongs here.

Always filter by key. A scenario with two scenes and an unfiltered handler
answers whichever one ends first. A `Cinematic` filter naming a key no scene
plays is a lint Error, so a typo costs the whole scenario, not one handler.

</details>

## Ship order lifecycle

The five events below report what became of a
[helm order](../actions/#helm-orders). They carry the SAME four fields -
`order` is the key the action named the order, `kind` is which of the five it
was (`Move` / `Align` / `Stop` / `Patrol` / `Orbit`), and `id` / `type_name`
are the ship - so one [`ShipOrder`](../filters/#shiporder) filter matches
whichever of them a handler listens for, and an `Entity` filter still works on
all of them.

```ron
(
    name: OnShipOrderComplete,
    filters: [ShipOrder((order: Some("close_the_gap")))],
    actions: [ForceRailgunFire((ship: "warship", section: "spinal"))],
),
```

<details class="explain">
<summary>Show explanation</summary>

An order that is REFUSED when it is issued - a dangling ship id, a player's
ship, an empty patrol route, an impossible tolerance - fires nothing at all.
It was never installed, so there is nothing to report on. The lint catches
each of those before the scenario runs.

A key is reusable: give the same order again and the lifecycle runs again.

</details>

## OnShipOrderComplete

Fires exactly once when an order reaches what it was told to reach.

<details class="explain">
<summary>Show explanation</summary>

What "reached" means is per order:

- [`MoveShipTo`](../actions/#moveshipto) and
  [`StopShip`](../actions/#stopship) complete when the ship's autopilot lets
  go - inside the standoff, or at rest.
- [`ForceAlign`](../actions/#forcealign) completes when the aim is inside its
  authored tolerance and steady there.
- [`PatrolShip`](../actions/#patrolship) completes at the END of its one
  loop, back where it started - not at each waypoint.
- [`OrbitShip`](../actions/#orbitship) completes when the ring is
  ESTABLISHED, and then keeps holding it.

Completion says the CONDITION was met, not that the behavior stopped. `Move`,
`Stop` and `Patrol` release the helm as they report; `Align` and `Orbit` keep
holding until something else takes it.

</details>

## OnShipOrderInterrupted

Fires when an AI ship breaks off its order to fight. Only an AI ship can, and
only one whose `order_interruption` policy says so (see
[Spaceship](../objects/#spaceship)); the default policy is never, and a
`None`-controller ship has no bot to break off in the first place.

```ron
(
    name: OnShipOrderInterrupted,
    filters: [ShipOrder((ship: Some("picket")))],
    actions: [NarrativeCue((speaker: "Picket", text: "Contact. Breaking off."))],
),
```

<details class="explain">
<summary>Show explanation</summary>

The order is NOT lost. It is parked: the ship keeps the key, the kind and its
place in the route, the AI takes the helm back and fights, and when the signal
clears the same order picks up from where it stopped - see
[`OnShipOrderResumed`](#onshiporderresumed).

A beat gated on the COMPLETION still waits, correctly: an interrupted patrol
has not swept the belt yet.

</details>

## OnShipOrderResumed

Fires when an interrupted order is picked back up - the hostile is gone, or
the damage has stopped, depending on the ship's policy.

<details class="explain">
<summary>Show explanation</summary>

Pairs one-for-one with
[`OnShipOrderInterrupted`](#onshiporderinterrupted), and can pair with it
several times over one order's life. The resumed order flies its OWN
directive, from the leg it was on - not a fresh copy from the top.

</details>

## OnShipOrderCanceled

Fires when an unfinished order is called off: either
[`ClearShipOrder`](../actions/#clearshiporder), or a second helm order
replacing it.

<details class="explain">
<summary>Show explanation</summary>

Cancellation is not completion, and a beat gated on the completion correctly
never runs. This is the event for the OTHER side of that: cleaning up a
readout, or telling the player the approach was called off.

An order that had already reported a terminal outcome says nothing more, so
clearing a ship that is holding a finished
[`ForceAlign`](../actions/#forcealign) is silent - the align already
completed.

</details>

## OnShipOrderFailed

Fires when an order can no longer be flown. The hull lost the flight computer
or the drives the order runs on, or no single loaded well answers an
[`OrbitShip`](../actions/#orbitship) target, or the well is lost or will not
hold a ring before the ring is established.

<details class="explain">
<summary>Show explanation</summary>

This is the event that keeps a `Sequence` gate from waiting forever on a beat
that can never land. A wreck does not arrive.

It reports the ORDER, not the ship: a hull that is destroyed outright is
[`OnDestroyed`](#ondestroyed) and [`OnDefeated`](#ondefeated), which is what a
kill objective should be waiting on. Failure is for the ship that is still
there and can no longer do the job.

Weapon actions have no lifecycle at all - what a shot produces is the weapon's
own event chain.

</details>

## OnDefeated

Fires exactly once when a ship leaves combat through neutralization or direct
physical destruction. Payload: `id` and `type_name` of the defeated ship - the
event for kill objectives and encounter progression that do not care whether a
wreck remains.

```ron
(
    name: OnDefeated,
    filters: [Entity((id: Some("raider")))],
    actions: [ /* complete the encounter once */ ],
),
```

<details class="explain">
<summary>Show explanation</summary>

Ordering is fixed:

- Neutralization: `OnDefeated`, then `OnNeutralized`.
- Direct ship destruction: `OnDefeated`, then `OnDestroyed`.
- Later destruction of an already-neutralized wreck: `OnDestroyed` only.

Scripted despawn, scenario teardown, and boundary cleanup fire none of these
edges.

</details>

## OnDestroyed

Fires when a scenario object is physically destroyed: an asteroid breaks, or a
ship dies through the section-explosion pipeline. Payload: `id` and
`type_name` of the DESTROYED object, and `controlled`, true when the player
controlled it then; there is no other party.

A Switch moves the player's control to another ship or station and keeps
every id, so the loss of the player's hull is a `controlled` read, not an
id:

```ron
(
    name: OnDestroyed,
    once: true,
    filters: [
        Expression((Equal(
            Term(Factor(Event("controlled"))),
            Term(Factor(Literal(Boolean(true)))),
        ))),
    ],
    actions: [Outcome((outcome: Defeat, message: Some("Your ship was destroyed.")))],
),
```

```ron
(
    name: OnDestroyed,
    filters: [ Entity((type_name: Some("asteroid"))) ],
    actions: [ /* bump a counter */ ],
),
```

<details class="explain">
<summary>Show explanation</summary>

Type names are the object-kind constants: `"anchor"`, `"asteroid"`,
`"planet"`, `"spaceship"`, `"beacon"`, `"light"` - see
[Scenario objects](../objects/).

</details>

## OnNeutralized

Fires when a ship that was ARMED loses all working weapons, or loses the
flight computer it once had - combat-dead, hull possibly intact, still in the
world. Payload: `id`, `type_name` of the neutralized ship; no other party.

```ron
(
    name: OnNeutralized,
    filters: [Entity((id: Some("derelict_gunship")))],
    actions: [
        ObjectiveComplete((id: "disarm_gunship")),
        NarrativeCue((speaker: "Control", text: "Guns down. The wreck is yours.")),
    ],
),
```

<details class="explain">
<summary>Show explanation</summary>

A brain-dead ship cannot aim or fly, whatever else survives; thrusters play
no part in the rule. The ship is NOT despawned, so no `OnDestroyed` fires
with it. A ship that never had a computer (a bare emplacement) only
neutralizes by losing its guns.

A neutralized AI ship stays neutralized. The player's ship does not: once a
repair, a rebuild or an SOS rescue brings back what the rule needs, it is
back in the fight, and enemies target it again. Losing it again fires
`OnNeutralized` again.

Use `OnNeutralized` only when the persistent-wreck distinction matters. Use
`OnDefeated` for the shared combat outcome.

</details>

## OnEnter

Fires when a body's FIRST collider makes contact with a trigger area
(occupancy is refcounted per body, so a multi-section ship fires it once, on
the 0-to-1 transition). Payload: `id` is the AREA; `other_id` /
`other_type_name` are the ENTERING body.

Match one area and one specific entering ship:

```ron
(
    name: OnEnter,
    filters: [
        Entity((
            id: Some("safe_zone"),
            other_id: Some("player_spaceship"),
        )),
    ],
    actions: [ /* player arrived */ ],
),
```

<details class="explain">
<summary>Show explanation</summary>

Two things produce trigger areas: the
[`CreateScenarioArea`](../actions/#createscenarioarea) action and a
[`Beacon`](../objects/#beacon) with `area_radius` set. Both report under their
own id. Entering an area moves no cargo.

Or accept any spaceship that enters that area by filtering the other party's
type:

```ron
(
    name: OnEnter,
    filters: [
        Entity((
            id: Some("repair_zone"),
            other_type_name: Some("spaceship"),
        )),
    ],
    actions: [ /* a ship entered */ ],
),
```

Notes:

- The entering body must itself be a scenario object (carry an id and type
  name) to be reported.
- An area created AROUND a body already inside it still fires `OnEnter` -
  the fresh overlapping pair counts as an entry. So arming a zone late, or
  spawning it on top of the player, works. (This was once not true; do not
  design around the old behavior.)
- `OnEnter` is a plain event, not a state: if the handler's variable gate is
  not open yet when the body enters, the entry is consumed and will NOT
  re-fire when the gate opens later. Place areas so the entry happens after
  the gate opens, or gate on a variable the repeat pulses can re-check
  (`OnUpdate` + occupancy variables you maintain yourself).

</details>

## OnExit

The complement: fires when a body's LAST collider leaves the area (the
1-to-0 transition). Same payload shape as `OnEnter`.

```ron
(
    name: OnExit,
    filters: [
        Entity((
            id: Some("repair_zone"),
            other_id: Some("player_spaceship"),
        )),
    ],
    actions: [ /* player left the repair zone */ ],
),
```

<details class="explain">
<summary>Show explanation</summary>

A body despawned while inside an area fires NO `OnExit` for itself - its
occupancy rows are pruned silently.

Use `other_type_name: Some("spaceship")` instead of `other_id` when every ship
leaving the area should match.

A generated world's `bounds` block (see [World](../scenarios/#world)) is an
area named `bounds` the loader spawns before `OnStart`, so `id:
Some("bounds")` here is how a scenario answers the player leaving it.

In a generated world the entering body may be one the generator placed - a
rock, a derelict - whose id (`sector_n2_0_0_background_rock_3`) exists only
at runtime. You cannot write that id in a filter or an action (lint refuses
it); pass it on from the event instead with
[`ObjectiveMarkerAttach((target_id: "$other_id", ..))`](../actions/#objectivemarkerattach).

</details>

## Player maneuver completion

`OnGotoComplete` and `OnStopComplete` report successful terminal conditions
from the player's real autopilot. They do not fire when manual input cancels a
maneuver, a target disappears, or the ship loses the ability to continue.
Scripted and AI ship orders use the separate
[`OnShipOrderComplete`](#onshipordercomplete) lifecycle.

`OnGotoComplete` carries the reached target as `id` and the player ship as
`other_id` / `other_type_name`. The target still exists while the handler runs,
so this is the safe event on which to remove a temporary navigation beacon:

```ron
(
    name: OnGotoComplete,
    once: true,
    filters: [Entity((
        id: Some("transit_mark"),
        other_id: Some("cutter"),
    ))],
    actions: [
        ObjectiveComplete((id: "transit")),
        DespawnScenarioObject((id: "transit_mark")),
    ],
),
```

`OnStopComplete` carries the braked player ship as `id` / `type_name`. It
reports the maneuver ending, which is a deadband and not a dead stop - a drift
the drive is not pointing at is released at up to 7.5 m/s - so a beat that needs
the hull genuinely still should gate on a
[`Speed` query](../expressions/#queries-and-watched-variables) as well:

```ron
(
    name: OnStopComplete,
    once: true,
    filters: [Entity((id: Some("cutter")))],
    actions: [ObjectiveComplete((id: "come_to_rest"))],
),
```

A GOTO that reaches a gravity well and transitions directly into a viable
ORBIT does not complete as GOTO; use the orbit lifecycle for that maneuver.

## Orbit lifecycle

Five events describe ORBIT without hidden timing: `OnOrbitStart`,
`OnOrbitStable`, `OnOrbitLap`, `OnOrbitUnstable`, `OnOrbitEnd`. All five carry
`id` = well and `other_id` / `other_type_name` = orbiting ship.

<details class="explain">
<summary>Show explanation</summary>

- `OnOrbitStart`: the maneuver engages for a well. The ship may still be
  aligning or burning toward its ring.
- `OnOrbitStable`: velocity error enters the autopilot's stable Hold band. It
  can fire again after stability is recovered.
- `OnOrbitLap`: the ship accumulates one net revolution in the planned travel
  direction. It fires again for each later complete lap.

  Counting starts when the ship first reaches the ring, not when the verb
  engages: the approach curves around the well and would otherwise bank most of
  a lap before the orbit began. From there it survives everything the autopilot
  does on the ring - an ORBIT that drops out of the stable band is correcting,
  not leaving - and only an absence of five seconds or more writes the partial
  lap off and starts it again at the ring. A lap objective therefore does not
  punish a player for one nudge.
- `OnOrbitUnstable`: velocity error leaves Hold while ORBIT stays engaged.
- `OnOrbitEnd`: a surviving ship cancels ORBIT, changes verb, loses flight
  capability, loses the well, or switches wells. Ship destruction emits only
  `OnDestroyed`, consistent with area despawn not emitting `OnExit`.

Switching wells queues `OnOrbitEnd` for the old well, then `OnOrbitStart` for
the new one. Ending a stable orbit emits only `OnOrbitEnd`, not an unstable
edge first.

A mission that requires one physical lap listens directly:

```ron
(
    name: OnOrbitLap,
    once: true,
    filters: [Entity((id: Some("planetoid"), other_id: Some("player_spaceship")))],
    actions: [ObjectiveComplete((id: "orbit_once"))],
),
```

A continuous eight-second stable hold uses a timer instead:

```ron
(
    name: OnOrbitStable,
    filters: [Entity((id: Some("planetoid"), other_id: Some("player_spaceship")))],
    actions: [TimerStart((key: "orbit_hold", seconds: Term(Factor(Literal(Number(8.0))))))],
),
(
    name: OnOrbitUnstable,
    filters: [Entity((id: Some("planetoid"), other_id: Some("player_spaceship")))],
    actions: [TimerCancel((key: "orbit_hold"))],
),
(
    name: OnOrbitEnd,
    filters: [Entity((id: Some("planetoid"), other_id: Some("player_spaceship")))],
    actions: [TimerCancel((key: "orbit_hold"))],
),
(
    name: OnTimerEnd,
    filters: [Timer((key: "orbit_hold"))],
    actions: [ObjectiveComplete((id: "hold_orbit"))],
),
```

</details>

## Lock lifecycle

Player locks expose four one-shot edges: `OnTravelLockStart` /
`OnTravelLockEnd` for the travel (white, navigation) lock landing on and
leaving its target, `OnCombatLockStart` / `OnCombatLockEnd` for the combat
(red) lock. All four carry the locked target as `id` and the locking player
ship as `other_id` / `other_type_name`.

<details class="explain">
<summary>Show explanation</summary>

A held lock stays quiet. AI locks do not fire scenario events. A direct
target switch queues end for the old target, then start for the new target.

```ron
(
    name: OnTravelLockStart,
    filters: [Entity((
        id: Some("anchorage"),
        other_id: Some("player_spaceship"),
    ))],
    actions: [
        VariableSet((key: "surveyed", expression: Term(Factor(Literal(Number(1.0)))))),
        // ... the survey beat ...
    ],
),
(
    name: OnTravelLockEnd,
    filters: [Entity((
        id: Some("anchorage"),
        other_id: Some("player_spaceship"),
    ))],
    actions: [
        // ... react to losing the survey target ...
    ],
),
```

Use the combat pair for the red lock. To react to any locked target, omit
`id`; keep `other_id` when the locking ship must be `player_spaceship`.

</details>

## Docking lifecycle

Two edges describe a dock: `OnDocked` when the clamp is made and `OnUndocked`
when it comes off. Both carry the hull that was docked WITH as `id` /
`type_name` and the ship that ASKED for the dock as `other_id` /
`other_type_name`, and the release keeps the roles the capture set - so one
pair of ids filters both edges.

<details class="explain">
<summary>Show explanation</summary>

`DOCK` is a player verb, so `other_id` is the player's ship and `id` is
whatever it flew up to. Its `type_name` tells a station from a ship: a living
station reads `living_station`, a dead one `derelict_station` (spawned dead,
or a living one that lost its last turret), and any other hull `spaceship`.
That is how a beat asks for "any living station" in a generated world, where
no author can write the station's id:

```ron
(
    name: OnUndocked,
    once: true,
    filters: [Entity((
        type_name: Some("living_station"),
        other_id: Some("player"),
    ))],
    actions: [
        Objective((id: "find_help", message: "Find another living station")),
    ],
),
```

`OnDocked` fires when the clamp exists, which is before the sleeves finish
reaching across the gap - the joint is what holds the pair, and the tubes are
art that follows it.

`OnUndocked` fires for EVERY ending, and carries no reason code: either pilot
pressing DOCK again, a shot-off docking port, or one of the two ships dying. What a beat owes the pair
back - the objective, the next order, the clearance to leave - is the same
whichever way the clamp came off, and a scenario that must tell the endings
apart has `OnDestroyed` to do it with.

Only a pair that dies WHOLE stays quiet, the way `OnExit` and `OnOrbitEnd` do
for a despawned body. One hull dying is a release like any other: the survivor
is free, and it is told so.

A delivery beat that opens when the player clamps on and closes when it lets
go:

```ron
(
    name: OnDocked,
    once: true,
    filters: [Entity((
        id: Some("supply_tender"),
        other_id: Some("player_spaceship"),
    ))],
    actions: [
        ObjectiveComplete((id: "make_contact")),
        Objective((id: "carry_cargo", message: "Objective: Run the cargo home")),
    ],
),
(
    name: OnUndocked,
    filters: [Entity((
        id: Some("supply_tender"),
        other_id: Some("player_spaceship"),
    ))],
    actions: [
        VariableSet((key: "cargo_aboard", expression: Term(Factor(Literal(Number(1.0)))))),
    ],
),
```

To react to a dock with anything, omit `id` and keep `other_id`.

</details>

## Hold events

Fourteen edges report what a ship's cargo and purse do. Each fires ONCE per
occurrence from the system that did the work, never from a poll of the
inventory, so a handler counts occurrences, not frames.

| event | `id` is | `other_id` is | extra fields |
|---|---|---|---|
| `OnMined` | the rock | the mining ship | `item` (the ore of a rock with a RON kind table), or `asteroid` (the `.nova` asteroid whose `OnAsteroidMined` drops its cargo), `count` (corners the pulse flipped) |
| `OnPickedUp` | the ship whose intake took the stack | none | `canister`, `item`, `count` |
| `OnJettisoned` | the ship whose intake dropped the stack | none | `canister`, `item`, `count` |
| `OnTraded` | the ship traded WITH | the player's ship | `trade` (`Buy` or `Sell`, from the player's side), `item`, `count`, `price_cr` |
| `OnCreditsChanged` | the ship whose purse moved | none | `previous_cr`, `current_cr`, `delta_cr` (signed), `cause` (`Trade`, `Take`, `Rebuild`, `Add`, `EscortHire`, `StationBuy`, `JobReward`, `GoalReward`, `Ceasefire`, `Craft`, `Rescue`, `Scenario` or `Cheat`) |
| `OnRepaired` | the repaired ship | none | `section` (the Hull pane code, `CTL-1`), `item`, `count` (plates the job fitted; one event when the job ends, stops or is cancelled with at least one plate fitted) |
| `OnItemUsed` | the ship that used the item | none | `item` (one taken from the cargo) |
| `OnRebuilt` | the rebuilt ship | none | `section` (the code the lost section had, `PDC-1`), `parts` (every recipe part, item id to count; for an SOS rescue, only those taken from the cargo), `price_cr` (work plus bought parts; for an SOS rescue, the section's share of the charge after the fee) |
| `OnAdded` | the refitted ship | none | `section` (the new section's Hull pane code, `PDC-3`), `part` (its section prototype id), `at` and `point` (the code and socket id it mounts on), `parts` (every part of its recipe), `price_cr` (work plus bought parts) |
| `OnEscortHired` | the ship that hired | none | `escort` (the worker's generated id), `hull` (its name), `price_cr` (one shift's job fee) |
| `OnStationBought` | the ship that bought | none | `station` (the station's id, `sector_0_n1_0_cluster_0_n1_0_station_0`), `price_cr` (its sections, hold and credits at ask, times 2) |
| `OnStripped` | the ship that stripped | none | `hull` (the wreck's id, or the ship's own id for a delete), `section` (the stripped section's code on that hull, `PDC-1`; a strip's last is the port the player docked through), `parts` (every part the strip put in the cargo, item id to count) |
| `OnStored` | the station whose storage took the stack | the player's ship | `item`, `count` |
| `OnWithdrawn` | the station whose storage gave the stack, a dead one looted by Take all or Strip included | the player's ship | `item`, `count` |

<details class="explain">
<summary>Show explanation</summary>

The pair events follow the docking rule: the PASSIVE party is `id` and the
ship that acted is `other_id`. A rock is mined, a tender is traded with, a
station is stored at. The
single-ship events name the ship the cargo or purse belongs to.

`OnMined` fires per paying pulse: a pulse that flips no corner is silent, and
`count` is the corners it did flip. On a rock with a RON kind table that is
the ore that lands in the cargo, if the intake catches the chips. A rock whose
`.nova` `OnAsteroidMined` handler drops its cargo yields no ore per corner: its
event carries `asteroid` and no `item`, so a filter on `event.item` never
passes on it.

`OnItemUsed` fires once per use that takes the item and starts its effect,
from the Inventory pane's `Use`. A refused use (an effect already running,
nothing to repair, no item held) takes nothing and raises nothing. `OnPickedUp` and `OnJettisoned` fire
once per STACK: a canister holding two item kinds raises two events with the
same `canister`. A ship with room for only part of a canister takes whole
items and raises `OnPickedUp` with the `count` it took; the rest is picked up
later under the same `canister`.

`OnTraded` fires once per confirmed trade on the player's queue, so a buy of
four rations is one event with `count: 4`. The credits move it causes raises
one `OnCreditsChanged` per party, `cause: Trade`, in the same frame; the
loot-take of a dead ship's purse raises one with `cause: Take`; a rebuild
raises one per party with `cause: Rebuild`, the ship paying and the station
paid, and an add one per party with `cause: Add`. An escort hire, and each
renewal of a hire, raises one, for the player only, with
`cause: EscortHire`: the fee goes to no one. A Switch moves no credits and
raises none of these events. A station buy raises
one, for the player only, with `cause: StationBuy`: the price goes to the
civilization, so the station's purse does not move. A Craft that pays
station fees raises one per party with `cause: Craft`, the ship paying the
fees and the station paid; a step that runs on board moves no credits. An
SOS rescue raises one, for the player only, with `cause: Rescue`, when the
station answers: the whole charge, fee and rebuilds together. Its
`OnRebuilt` events, raised at the same answer, each carry that section's
share of the charge after the fee. A refused call raises none. A
[`GrantCredits`](../actions/#grantcredits) action raises one with
`cause: Scenario`. An armed `credits <target> add`
or `credits <target> set` command raises one with `cause: Cheat`. A move that
leaves the purse unchanged raises nothing. `OnStored` and `OnWithdrawn` fire
once per confirmed move and move no credits, so they raise no
`OnCreditsChanged`. A [`GiveItems`](../actions/#giveitems) or
[`TakeItems`](../actions/#takeitems) action changes a ship's or station's cargo and raises none
of these events.

Trades, stores, withdraws, repairs, rebuilds, adds, escort hires and station buys come from the interface panes, which run while the world
is paused: their events arrive on the first simulation tick after the pane
closes. Intake and mining events arrive the frame the cargo changes.

A prospecting berth that wants one of each:

```ron
(
    name: OnTraded,
    once: true,
    filters: [Entity((id: Some("example_tender"), other_id: Some("player_spaceship")))],
    actions: [ObjectiveComplete((id: "prospect_trade"))],
),
(
    name: OnMined,
    once: true,
    filters: [Entity((id: Some("example_ore_rock"), other_id: Some("player_spaceship")))],
    actions: [ObjectiveComplete((id: "prospect_mine"))],
),
(
    name: OnRepaired,
    once: true,
    filters: [Entity((id: Some("player_spaceship")))],
    actions: [ObjectiveComplete((id: "prospect_repair"))],
),
```

The example mod's `example_prospect` scenario runs all but `OnRebuilt`,
`OnAdded`, `OnEscortHired`, `OnStationBought`, `OnStripped`, `OnStored` and
`OnWithdrawn`.

</details>

## Job events

Four events follow one job of a generated world from the accept to its
end: a job of a station board or a job a [`PostJob`](../actions/#postjob)
action posted. All four carry the same job fields; `OnJobHandedIn` adds
`other_id` and `OnJobDropped` adds `cause`.

A job hailed in space, which a stranded hull of an
[encounter](../mod-files/#encounters) offers, fires no job events. Its pay
is one [`OnCreditsChanged`](#hold-events) event with cause `JobReward` on
the player's ship.

| field | type | value |
|---|---|---|
| `id` | text | the job's id: `<station id>#<slot>.<posting>` for a slot job, `<station id>#<key>` for a `PostJob` job |
| `kind` | text | `Delivery`, `Salvage`, `Escort`, `Distress`, `Bounty` or `Supply`. The Jobs pane and the Map use the same names |
| `station` | text | the scenario id of the station that posted the job, the part of `id` before `#` |
| `reward_cr` | number | the reward the hand-in pays, in credits |
| `post_key` | text | the `key` of the [`PostJob`](../actions/#postjob) that posted the job; empty for a job a board posted |
| `other_id` | text | `OnJobHandedIn` only: the scenario id of the hull the reward was paid to, the hull the player controlled at the hand-in |
| `cause` | text | `OnJobDropped` only: `Lost` or `Abandoned` |

| a job's life | events, in order |
|---|---|
| accepted, worked, handed in | `OnJobAccepted`, `OnJobDone`, `OnJobHandedIn` |
| accepted, then its hauler, wreck, caller or poster is lost | `OnJobAccepted`, `OnJobDropped` with `cause` `Lost` |
| accepted, then dropped from the Jobs pane | `OnJobAccepted`, `OnJobDropped` with `cause` `Abandoned` |

Read a field with [`event.<field>`](../expressions/#event-fields):

```ron
(
    name: OnJobHandedIn,
    filters: [
        Expression((Equal(
            Term(Factor(Event("kind"))),
            Term(Factor(Literal(String("Escort")))),
        ))),
    ],
    actions: [
        VariableSet((key: "last_escort_pay", expression: Term(Factor(Event("reward_cr"))))),
    ],
),
```

<details class="explain">
<summary>Show explanation</summary>

`id` is the JOB's id, not an entity id: there is no `type_name`, and an
`Entity` filter on `id` matches a job id here, not a scenario object.

Only a generated world posts job boards. A scenario with no `world:` line
(a `Void` world) that names one of the four is a lint error: the event can
never fire there.

A Load restores held, done and completed jobs and fires none of the four,
so a `once` handler on any of them never runs twice for one job.

</details>

## OnJobAccepted

Fires once per successful accept from the Jobs pane, after the job is held.
A refused accept fires nothing.

```ron
(
    name: OnJobAccepted,
    once: true,
    actions: [ObjectiveComplete((id: "first_contract"))],
),
```

## OnJobDone

Fires when a held job's work is finished: the job stays held and waits for
its hand-in at the posting station. An event job fires once. A `Salvage` or
a `Delivery` fires each time its stack comes aboard: the stack leaving the
cargo makes the job not done again.

| kind | done when |
|---|---|
| `Salvage` | cargo has the asked units the player took off the wreck, docked with it or not |
| `Escort` | the hauler reaches its mark |
| `Distress` | the player docks with the caller |
| `Bounty` | the hull is neutralized or destroyed |
| `Supply` | the player docks with the caller with the whole stack aboard, and the dock takes it |
| `Delivery` | cargo has the asked units |

## OnJobHandedIn

Fires once per successful hand-in from the Jobs pane, after the reward is
paid and the job is listed completed. A refused hand-in fires nothing. The
payout itself is two [`OnCreditsChanged`](#hold-events) events with cause
`JobReward`, one for each party, raised before this one.

`other_id` names the hull that handed the job in, read at the hand-in, and
is empty for a hull with no id. A Switch afterwards does not change it. Pay
that hull a bonus with [`GrantCredits`](../actions/#grantcredits)
`$other_id`, which pays the hull itself even after a Switch takes its id,
and post the line on the `OnCreditsChanged` it raises, so a refused grant
posts nothing:

```ron
(
    name: OnJobHandedIn,
    once: true,
    actions: [GrantCredits((ship: "$other_id", amount: 50))],
),
(
    name: OnCreditsChanged,
    once: true,
    filters: [
        Expression((Equal(
            Term(Factor(Event("cause"))),
            Term(Factor(Literal(String("Scenario")))),
        ))),
    ],
    actions: [NarrativeCue((speaker: "Station Control", text: "Bonus paid."))],
),
```

## OnJobDropped

Fires once when a held job ends with no hand-in. The posting is retired:
the job is never offered or accepted again.

| `cause` | what happened |
|---|---|
| `Lost` | the posting station was neutralized or destroyed; or, before the job was done, its hauler, wreck or caller was; or the escort hauler's leg order failed |
| `Abandoned` | the player confirmed Drop in the Jobs pane |

## Goal events

Two events follow the [start role goal](../start-roles/#the-goal) of a
generated world, one step at a time. Both carry the same fields:

| field | type | value |
|---|---|---|
| `step` | number | the step's place in the goal, from 1 |
| `reward_cr` | number | the reward the step's hand-in pays, in credits |

`OnGoalStepDone` fires once when the current step's line reads met. A step
met at a Load fires none. `OnGoalStepHandedIn` fires once per successful
hand-in from the Jobs pane, docked or in flight, after the reward is paid.
The payout itself is one [`OnCreditsChanged`](#hold-events) event with
cause `GoalReward` on the player's ship. It fires on the next game tick,
after this one: the open interface holds the game, so it comes once the
pane shuts. A step
whose count was already reached when the step before it was paid fires
`OnGoalStepDone` right after that hand-in. A scenario with no `world:`
line that names either event is a lint error: it has no start role.

## OnRelationChanged

Fires once each time a civilization's relation with the player moves on a
generated world.

| field | type | value |
|---|---|---|
| `civilization` | text | the civilization's id, `civ_<x>_<y>_<z>@<seed>`, a negative index written `n<abs>` |
| `from` | text | the relation before: `Ally`, `Neutral` or `Enemy` |
| `to` | text | the relation after: one step from `from`, or any other relation after a `SetRelation` |

| what steps a relation | step |
|---|---|
| the third intact hull of a civilization the player neutralizes inside one hour | that civilization one down |
| the same step, reaching a living neighbour | an Ally of that civilization one down, an Enemy of it one up: one event each |
| the third job handed in at a civilization's stations | one up |
| two hours with no new offence against a civilization the player's kills made Enemy | `Enemy` to `Neutral` |
| a Ceasefire bought on the Factions pane | `Enemy` to `Neutral` |
| a [`SetRelation`](../actions/#setrelation) action that names another relation | to that relation, one event |

```ron
(
    name: OnRelationChanged,
    filters: [
        Expression((Equal(
            Term(Factor(Event("to"))),
            Term(Factor(Literal(String("Enemy")))),
        ))),
    ],
    actions: [VariableSet((key: "made_an_enemy", expression: Term(Factor(Literal(Boolean(true))))))],
),
```

<details class="explain">
<summary>Show explanation</summary>

A step that the relation cannot take fires nothing: an Ally's third merit and
an Enemy's third offence leave it where it is.

A provocation fires nothing. Fire on a Neutral or Ally body makes its
civilization's ships act Enemy for fifteen minutes, but the relation the
table holds does not move, and it is the table this event reports.

A civilization has no authored id, so a handler cannot name one ahead of
time. Compare `event.civilization` with a value an earlier event stored, or
gate on `event.from` and `event.to` alone.

A Load restores every relation and fires none. Only a generated world has
civilizations: on a `Void` world the event is a lint error.

</details>

## OnSectorEntered

Fires once each time the player's ship leaves one sector of a generated
world for another, the frame the HUD posts `SECTOR (x, y, z)`.

| field | type | value |
|---|---|---|
| `sector` | text | the sector entered, as its id text `sector_<x>_<y>_<z>`, a negative index written `n<abs>` |
| `x`, `y`, `z` | number | the entered sector's indices |
| `from` | text | the sector left, as its id text |

```ron
(
    name: OnSectorEntered,
    once: true,
    filters: [
        Expression((GreaterThan(
            Term(Factor(Event("x"))),
            Term(Factor(Literal(Number(2.0)))),
        ))),
    ],
    actions: [ObjectiveComplete((id: "go_east"))],
),
```

<details class="explain">
<summary>Show explanation</summary>

The sector the player starts in is not a crossing: a New Game, a Load and a
Retry fire nothing for the first cell, wherever the last world ended.

The event carries no `id`, so an `Entity` filter never matches it. Read the
fields with [`event.<field>`](../expressions/#event-fields).

Only a generated world has sectors: on a `Void` world the event is a lint
error.

</details>

## OnInterfaceOpened

Fires once each time the player opens the interface from flight. It carries
no fields.

```ron
(
    name: OnInterfaceOpened,
    once: true,
    actions: [ObjectiveComplete((id: "take_a_job"))],
),
```

<details class="explain">
<summary>Show explanation</summary>

Only the step from flight into the interface counts. Coming back to the
interface from a modal opened over it fires nothing, and neither does a Load.

A `once` handler here is spent in the save, so a Load after the first open
does not run it again. That is how the open world's held **Take a job** chip
leaves on the first open and stays gone.

</details>

## Dispatch order (what you can rely on)

- Events queue and drain FIFO within a frame; for each event, handlers run
  in AUTHORED order; within a handler, actions run in authored order.
- Actions mutate the event world immediately (a later filter in the same
  frame sees the new variable values), but their WORLD effects (spawns,
  despawns) land together at the end-of-frame sync - and an
  `ObjectiveMarkerAttach` ordered after a `SpawnScenarioObject` in the same
  handler does see the fresh object.
- Never depend on handler order across DIFFERENT events; gate on variables.
- `OnTraded` and its two `OnCreditsChanged` land on the same tick, trade
  first; which party's credits event runs first is not promised.
