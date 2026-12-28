# Filters

When an event fires, a handler runs its actions only if every `filter` line in the handler passes (logical AND). A handler with no `filter` line always runs on its event. There are six filter kinds: `Entity` matches objects in the event payload, `Timer` matches a timer key, `Cinematic` matches a scene key, `ShipOrder` matches a ship order outcome, `Expression` evaluates a condition over variables or payload fields, and `Conditional` combines other filters with boolean logic.

| filter | tests | typical use |
|---|---|---|
| [`Entity`](#entity) | which objects the event is about | "this beacon, entered by the player" |
| [`Timer`](#timer) | a timer event key | "the orbit hold timer ended" |
| [`Cinematic`](#cinematic) | a cinematic key | "the strike approach cinematic ended" |
| [`ShipOrder`](#shiporder) | a ship order outcome | "the warship reached its firing position" |
| [`Expression`](#expression) | a condition over variables and payload fields | "the counter is past 4 and the flag is 0" |
| [`Conditional`](#conditional) | other filters combined with boolean logic | "not the player", "picket A down or picket B down" |

## Entity

Each `Entity` filter field is optional. Every set field must match the event payload with exact string equality; unset fields are unconstrained.

```nova
// the beacon_1 area, entered specifically by the player ship
filter entity(id = "beacon_1", other_id = "player_spaceship")

// any asteroid
filter entity(type = "asteroid")

// any event that carries entity data at all
filter entity()
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | matches |
|---|---|---|---|
| `id` | optional string | `none` | the event subject's ID |
| `type` | optional string | `none` | the subject's object kind (`"anchor"`, `"asteroid"`, `"planet"`, `"spaceship"`, `"living_station"`, `"derelict_station"`, `"beacon"`, `"light"`) |
| `other_id` | optional string | `none` | the other party's ID |
| `other_type` | optional string | `none` | the other party's object kind |

Each event defines which object is the subject and which is the other party; see the payload tables in the [Events reference](../events/). Summary:

| event | `id` / `type` (subject) | `other_id` / `other_type` |
|---|---|---|
| `OnDefeated`, `OnDestroyed`, `OnNeutralized` | the defeated / destroyed / neutralized object | (none) |
| `OnEnter` / `OnExit` | the area (zone or beacon) | the body that entered / left |
| Orbit lifecycle events | the gravity well being orbited | the orbiting ship |
| Travel / combat lock start / end | the locked target | the locking player ship |
| `OnDocked` / `OnUndocked` | the hull that was docked with | the hull that requested the dock |
| `OnStart` / `OnUpdate` | (no payload - an `Entity` filter never matches) | (none) |

Two important rules:

- **Missing fields fail the filter.** If a filter sets a field that the event does not provide, the filter returns false. For example, `other_id` never matches on `OnDestroyed`, and any `Entity` filter returns false on `OnStart` or `OnUpdate`.
- **Filters only gate; they do not bind variables.** Matched IDs are not passed to actions; each action uses its own configured target ID.

</details>

## Timer

The `Timer` filter matches the `key` carried by [`OnTimerEnd`](../events/#ontimerend). It returns false on all other events.

```nova
filter timer(key = "orbit_hold")
```

<details class="explain">
<summary>Show explanation</summary>

Timer keys are scenario-local strings. This filter matches when `OnTimerEnd` reports that the timer finished; it does not test whether a timer is currently running.

</details>

## Cinematic

The `Cinematic` filter matches the `cinematic` key carried by [`OnCinematicFinished` and `OnCinematicSkipped`](../events/#cinematic-endings). It returns false on all other events.

```nova
filter cinematic(key = "strike_approach")
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | matches |
|---|---|---|---|
| `key` | string | required | the cinematic's authored key, exact match |

Cinematic keys are scenario-local strings. Include this filter on every cinematic handler when a scenario plays more than one cinematic. Lint reports an error for an empty key or a key that no [`Cinematic`](../actions/#cinematic) action in the scenario plays.

</details>

## ShipOrder

The `ShipOrder` filter matches the payload of the five [ship order events](../events/#ship-order-lifecycle) for [helm orders](../actions/#helm-orders). Every field is optional, and every set field must match exactly. It returns false on other events.

```nova
// the order this beat is waiting for
filter ship_order(order = "close_the_gap")

// any order the warship finishes
filter ship_order(ship = "warship")

// any alignment, by any ordered ship
filter ship_order(kind = align)
```

<details class="explain">
<summary>Show explanation</summary>

| field | type | default | matches |
|---|---|---|---|
| `order` | optional string | `none` | the key given to the helm action |
| `ship` | optional string | `none` | the ordered ship's ID |
| `kind` | optional kind | `none` | `Move` / `Align` / `Stop` / `Patrol` / `Orbit` (bare enum, no quotes) |

The event selects the outcome (completion, interruption, resume, cancellation, or failure), and the filter selects which order it applies to. Use two handlers with the same filter to handle both completion and failure.

With no fields set, `ship_order()` matches every ship order outcome.

Order keys come from [`MoveShipTo`](../actions/#moveshipto), [`ForceAlign`](../actions/#forcealign), [`StopShip`](../actions/#stopship), [`PatrolShip`](../actions/#patrolship), and [`OrbitShip`](../actions/#orbitship). Lint reports an error if a filter waits on an order key that no action in the scenario issues.

</details>

## Expression

An `Expression` filter evaluates a boolean condition node from the [expression grammar](../expressions/#conditions-the-boolean-root) (`LessThan`, `GreaterThan`, or `Equal`) and passes when it is true.

```nova
filter expression(
  greater_than(term(factor(name("asteroids_destroyed"))), term(factor(literal(number(4))))),
)
```

<details class="explain">
<summary>Show explanation</summary>

An `Expression` filter reads scenario variables and works on any event, including `OnUpdate`. To read fields from the event payload (such as checking which item was traded in `OnTraded`), use an [`event("field")`](../expressions/#event-fields) factor.

</details>

## Conditional

`Conditional` combines other filters of any kind (including nested conditionals) using positional syntax: `not(<filter>)`, `or(<filter>, <filter>)`, and `and(<filter>, <filter>)`.

```nova
// not the player
filter conditional(not(entity(id = "player_spaceship")))

// either picket still standing
filter conditional(
  or(
    expression(equal(term(factor(name("picket_a_down"))), term(factor(literal(number(0)))))),
    expression(equal(term(factor(name("picket_b_down"))), term(factor(literal(number(0)))))),
  ),
)
```

<details class="explain">
<summary>Show explanation</summary>

| variant | arity | passes when |
|---|---|---|
| `not(<filter>)` | 1 | the inner filter returns false |
| `or(<filter>, <filter>)` | 2 | either inner filter passes |
| `and(<filter>, <filter>)` | 2 | both inner filters pass |

Multiple `filter` lines in a handler already act as a top-level AND, so use `and(...)` inside `or(...)` or `not(...)`.

</details>

<a id="traps-for-the-unwary"></a>
## Common mistakes with filters

Check variable initialization, event payloads, and repeating events when a handler does not run as expected.

<details class="explain">
<summary>Show explanation</summary>

- **Evaluation errors return false.** An undefined variable, type mismatch, or division by zero logs an error and returns false, so the handler never runs. Initialize every variable in `OnStart` (unless maintained by a [watch](../expressions/#queries-and-watched-variables)). Content lint warns on reads of variables that are never written or watched.
- **Unserializable payloads return false.** If an event payload fails to serialize, the engine logs an error and `Entity` filters return false for that event.
- **Repeating events run actions repeatedly.** `OnUpdate` fires every frame, and lock/orbit events fire on every state transition. Add [`once`](../scenarios/#once---a-beat-that-happens-one-time) for one-time beats, or update the filter condition in your actions for recurring beats; see [recipes](../expressions/#recipes).

</details>
