# Variables and expressions

A scenario stores its variables in one flat table with string keys and typed values. [`VariableSet`](../actions/#variableset) writes a variable, [`Expression` filters](../filters/#expression) read variables, and [`HudReadout`](../actions/#hudreadout) displays them on the HUD. The variable store clears when the scenario ends or restarts.

Expressions use a small syntax tree with standard operator precedence:

```text
condition   LessThan | GreaterThan | Equal          (filters only)
expression  Add | Subtract | Term                   (the value root)
term        Multiply | Divide | Factor
factor      Literal | Name | Query | Event | Parens (the atoms)
```

Each node is a tuple variant with positional operands nested inline. Two common examples:

```nova
term(factor(literal(number(0))))     // the number 0
term(factor(name("beat")))           // read the variable "beat"
```

<a id="values-the-literal-types"></a>
## Literal value types

Expressions support three value types (`VariableLiteral`):

| variant | payload | example |
|---|---|---|
| `number(..)` | 64-bit float | `literal(number(4))` |
| `string(..)` | string | `literal(string("act_two"))` |
| `boolean(..)` | bool | `literal(boolean(true))` |

There is no null type and no separate integer type. Use `number` for counters.

<a id="factors-the-atoms"></a>
## Factors

| variant | payload | meaning |
|---|---|---|
| `literal(<literal>)` | a value | A constant value. |
| `name("var")` | a variable key | Reads that variable. An undefined name causes an evaluation error: a filter evaluates to false and `VariableSet` skips the write. |
| `query(<query>)` | a typed query | Reads a live value from the game world. See [Queries and watched variables](#queries-and-watched-variables). |
| `event("field")` | a payload field name | Reads a field from the current event payload. See [Event fields](#event-fields). |
| `parens(<expression>)` | a full expression | Groups a subexpression, for example to place an `Add` inside a `Multiply`. |

<a id="terms-multiply-divide"></a>
## Terms: multiply and divide

| variant | operands | semantics |
|---|---|---|
| `factor(<factor>)` | - | A single factor. |
| `multiply(<factor>, <term>)` | factor * term | `Number * Number` multiplies values. `Boolean * Boolean` performs logical AND. Other types cause a type error. |
| `divide(<factor>, <term>)` | factor / term | Numbers only. Dividing by `0.0` causes an evaluation error and fails closed instead of producing `NaN`. |

<a id="expressions-add-subtract-the-value-root"></a>
## Expressions: add and subtract

`VariableSet.expression` takes a value expression:

| variant | operands | semantics |
|---|---|---|
| `term(<term>)` | - | A single term. |
| `add(<term>, <expression>)` | term + expression | `Number + Number` adds values. `Boolean + Boolean` performs logical OR. `String + String` concatenates strings. Mixed types cause a type error. |
| `subtract(<term>, <expression>)` | term - expression | Numbers only. |

The left operand of `add` or `subtract` is a `term` (or `factor`), and the right operand is a full `expression`. For example, incrementing a counter looks like `add(factor(name("n")), term(factor(literal(number(1)))))`.

Chained operators associate to the right. `subtract(a, subtract(b, term(c)))` computes `a - (b - c)`. Use `parens` when you need `(a - b) - c`.

A three-term sum:

```nova
add(factor(name("a")), add(factor(name("b")), term(factor(name("c")))))
```

<a id="conditions-the-boolean-root"></a>
## Conditions

An [`Expression` filter](../filters/#expression) wraps a condition that compares two value expressions and returns a boolean:

| variant | operands | semantics |
|---|---|---|
| `less_than(<expr>, <expr>)` | numeric | True when `left < right`. Non-numbers cause a type error. |
| `greater_than(<expr>, <expr>)` | numeric | True when `left > right`. Non-numbers cause a type error. |
| `equal(<expr>, <expr>)` | same type | Numbers compare within an epsilon of `1e-6`. Strings and booleans compare for exact equality. Mixed types cause a type error. |

There are no `NotEqual`, `LessOrEqual`, or `GreaterOrEqual` nodes. To express those comparisons, wrap the filter in [`conditional(not(..))`](../filters/#conditional) or adjust the comparison (for example, write `> n - 1` for `>= n` on an integer counter).

## Queries and watched variables

Queries are read-only observations of the live game world. A scenario can expose a query as an auto-updating variable in `watches`:

```nova
watches = [
  { variable = "scenario_elapsed", query = scenario(property = elapsed) },
  {
    variable = "courier_speed",
    query = entity(filter = { id = "courier" }, property = speed),
  },
]
```

Read watched variables with `name("scenario_elapsed")` in filters, expressions, and HUD readouts. Watched variables are read-only, and writing to one with `VariableSet` is a lint error.

You can also use a query inline inside an expression. This example snapshots a ship's speed when the action runs:

```nova
variable_set(
  key = "speed_at_gate",
  expression = term(factor(query(entity(filter = { id = "courier" }, property = speed)))),
)
```

Supported queries:

| query | result | meaning |
|---|---|---|
| `scenario(property = elapsed)` | Number | Unpaused scenario time in seconds. Resets when the scenario ends. |
| `scenario(property = sector)` | String | Generated-world sector slug for the player's location, such as `sector_0_0_0` or `sector_1_0_n2` (using `n` for negative coordinates). Matches the `sector` field of `OnSectorEntered`. |
| `scenario(property = view)` | String | Active camera mode: `normal`, `free_look` while Free Look is held, or `combat` while combat mode is held. |
| `scenario(property = talking)` | Boolean | True while a narrative message is displayed or queued. Waiting for `false` triggers after the player reads or dismisses the last message. |
| `entity(filter = { id = "..." }, property = speed)` | Number | Speed of one matching entity in meters per second (m/s). |
| `entity(filter = { id = "..." }, property = bank)` | Number | Angle in degrees (0 to 90) between the ship or station's right axis and the world horizontal plane. Level (right-side up or upside down) reads 0, and on its side reads 90. Pitch and yaw turns can also change this angle, so test for a clear lean (such as over 60 degrees). |
| `entity(filter = { id = "..." }, property = spin)` | Number | Angular speed of the entity in degrees per second around any axis. |
| `entity(filter = { id = "..." }, property = hull)` | Number | Remaining hull structure of the ship or station as a percentage from 0 to 100. |
| `entity(filter = { id = "..." }, property = incoming_torpedoes)` | Number | Torpedoes in flight that are aimed at the ship or station. A torpedo that is shot down, hits or burns out no longer counts. The count is also 0 before the first launch, so start to wait for 0 only after a torpedo is in flight. |
| `entity(filter = { id = "..." }, property = detection)` | Number | How far the AI ships detected the ship or station, from 0 to 100. It is the highest percentage of all AI ships that have `detection_seconds`, the same number that the HUD bar over the enemy shows. 100 is detected. The number then stays above 0 until each ship that detected it stops its search. AI ships without `detection_seconds` detect at once and do not count. |
| `entity(filter = { id = "..." }, property = credits)` | Number | Credits held by the ship or station. |
| `entity(filter = { id = "..." }, property = items("base/IronOre"))` | Number | Count of that item in the ship or station cargo. Returns 0 when the item is absent. |

`entity` queries require exactly one matching entity. If zero or multiple entities match, if the entity lacks velocity for `speed` or `spin`, or if the entity is neither a ship nor a station for `bank`, `hull`, `incoming_torpedoes`, `detection`, `credits`, or `items`, the query is unavailable and the expression fails closed. A missing value is treated as an error, not as zero.

`content lint` rejects `bank`, `hull`, `incoming_torpedoes`, `detection`, `credits`, and `items` queries on an entity id that is neither a ship nor a station, rejects an `items` id that no loaded bundle defines, and rejects `scenario(property = sector)` on a scenario without a generated `world`.

## Event fields

`event("field")` reads a field from the payload of the event being handled. Field names match the payload column in the [event reference](../events/). In the editor's typed form, write `event.field`.

This example filters `OnTraded` by item and price, then stores the sale price:

```nova
on OnTraded {
  filter expression(
    equal(term(factor(event("item"))), term(factor(literal(string("base/StoneOre"))))),
  ),
         expression(
    greater_than(term(factor(event("price_cr"))), term(factor(literal(number(100))))),
  )
  variable_set(key = "last_sale_cr", expression = term(factor(event("price_cr"))))
}
```

Text fields return a `String`, numeric fields return a `Number`, and boolean fields return a `Boolean`. Enum-like word fields (`trade`, `cause`, `kind`) return a `String` and compare against values such as `literal(string("Sell"))`. List fields such as `parts` cannot be read in expressions.

Where `event("field")` is valid:

| location | event payload read |
|---|---|
| Handler `filter` lines | The handler's event. |
| Handler `actions` (`VariableSet.expression`, `TimerStart.seconds`) | The handler's event. |
| `filters` of a step's `until` gate | The gate's event. |
| `actions` of a `Sequence` or `Cinematic` step | Not allowed (lint error). |

Step actions run on a later frame without the triggering event payload. To use an event field inside a step, copy it into a variable with `VariableSet` in the handler and read that variable in the step.

`content lint` rejects any field name that the event does not provide and lists the valid fields. At run time, a missing field causes an evaluation error: the filter evaluates to false and `VariableSet` skips the write.

<a id="the-typed-form-in-the-editor"></a>
## Typed expression syntax in the Mod Editor

Files store the full AST shown above. In the Mod Editor, an expression filter appears as one block whose `...` button opens a condition editor pop-up with `Compare`, `Left`, and `Right` rows. Leaf fields accept the short typed syntax below, and a variable picker lists the variables declared in the scenario.

Queries have their own `Query` block in the editor palette. You choose the query type (`Elapsed`, `Sector`, `View`, `Talking`, `Speed`, `Bank`, `Spin`, `Hull`, `IncomingTorpedoes`, `Detection`, `Credits`, `Items`) from a dropdown. Entity queries add an object picker, and `Items` adds an item picker.

A `VariableSet` action opens the same editor under `Key`, headed `Value` with a `Writes` row that accepts `+`, `-`, `*`, `/` and leaf values.

| typed in editor | stored in file |
|---|---|
| `4` | `term(factor(literal(number(4))))` |
| `"act_two"` | `term(factor(literal(string("act_two"))))` |
| `true` | `term(factor(literal(boolean(true))))` |
| `beat` | `term(factor(name("beat")))` |
| `beat + 1` | `add(factor(name("beat")), term(factor(literal(number(1)))))` |
| `(a + b) * 2` | `term(multiply(parens(..), factor(literal(number(2)))))` |
| `scenario.elapsed` | `term(factor(query(scenario(property = elapsed))))` |
| `scenario.sector` | `term(factor(query(scenario(property = sector))))` |
| `entity("courier").speed` | `term(factor(query(entity(filter = { id = "courier" }, property = speed))))` |
| `entity("player").credits` | `term(factor(query(entity(filter = { id = "player" }, property = credits))))` |
| `entity("player").items("base/IronOre")` | `term(factor(query(entity(filter = { id = "player" }, property = items("base/IronOre")))))` |
| `event.price_cr` | `term(factor(event("price_cr")))` |
| `beat == 3` | `equal(term(factor(name("beat"))), term(factor(literal(number(3)))))` |

Supported operators are `+`, `-`, `*`, `/` for values, `<`, `>`, `==` for conditions, and `( )` for grouping. Strings use double quotes with `\"` for an escaped quote. There is no `!=` or `&&` operator.

There is no unary minus operator. `-3` parses as the negative number literal `-3` at the start of a value, while `-` in `a - 3` is subtraction.

The typed text round-trips with the AST: opening and saving a scenario preserves unchanged expressions. `a - b - c` still groups to the right as `subtract(a, subtract(b, c))`, so use parentheses when you want `(a - b) - c`.

Invalid input is rejected with a parse error message and the field keeps its previous value. You can type a full expression such as `(a + b) * 2` into a single leaf, and the editor preserves required parentheses when formatting it back.

<a id="recipes"></a>
## Common expression patterns

Initialize every variable in `OnStart` because expression filters [fail closed](../filters/#traps-for-the-unwary) on undefined names.

**Increment a counter:**

```nova
variable_set(
  key = "points_reached",
  expression = add(factor(name("points_reached")), term(factor(literal(number(1))))),
)
```

**Count gate:** Use a second handler (often `OnUpdate`) with [`once`](../scenarios/#once---a-beat-that-happens-one-time) that triggers when a counter crosses a threshold. Prefer `> n - 1` over `== n` so a double increment cannot skip the gate:

```nova
on OnUpdate once count_reached {
  // fires at 2 or more
  filter expression(
    greater_than(term(factor(name("points_reached"))), term(factor(literal(number(1))))),
  )
  // ... the beat ...
}
```

**Timed trigger:** Compare `scenario_elapsed` against a threshold with `once`:

```nova
on OnUpdate once time_reached {
  filter expression(
    greater_than(term(factor(name("scenario_elapsed"))), term(factor(literal(number(30))))),
  )
}
```

Use a boolean flag only when another handler needs to read it. Use `once` when you only want a handler to fire one time.

**Repeating wave:** Gate on `elapsed > next_at`, then advance `next_at` inside the handler:

```nova
variable_set(
  key = "next_at",
  expression = add(factor(name("next_at")), term(factor(literal(number(30))))),
)
// ... spawn the wave ...
```

**Elapsed time since an event:** Store `scenario_elapsed` in a variable when the event happens, then test `elapsed > snapshot + grace` using `add` inside `parens`.

**Linear state machine:** Use one numeric `beat` counter. Filter each handler on `equal(beat, N)` and advance it with `variable_set(beat, N + 1)`. The Gauntlet uses this pattern (see the scenario-engine chapter in the [developer book](../../dev/)).

<a id="traps-for-the-unwary"></a>
## Common mistakes

- Expressions fail closed on undefined names, missing event fields, type mismatches, and division by zero. The engine logs an error, evaluates the filter as false, or skips the write without crashing. Initialize every variable in `OnStart`.
- At the value level, booleans only support `add` (logical OR) and `multiply` (logical AND). For filter logic, combine multiple `filter` lines (AND) or use [`Conditional`](../filters/#conditional) for OR and NOT.
