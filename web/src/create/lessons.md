# Training lessons for mods

A `lesson` adds one screen to the in-game handbook with a demonstration, short text, action bindings, a link to the wiki, and an optional practice scenario.

An enabled mod can add lessons to any category, or replace a base lesson by declaring its ID.

This page lists every lesson field. Declare a lesson in a `*.content.nova` file. For general syntax rules and asset schemes, see [`*.content.nova` syntax](../reference/#content-file-syntax).

## The lesson declaration

```nova
lesson {
  id = "my_mod_towing",
  category = advanced_flight,
  order = 70,
  title = "Towing a dead hull",
  media = loop(
    sheet = "self://training/towing.png",
    columns = 4,
    rows = 3,
    frames = 12,
    frames_per_second = 12,
    alt = "a tug closing on a drifting ship and matching its velocity",
  ),
  body = "Match the other ship's velocity before you close on it: hold {key:rcs_modifier} and press {key:autopilot_stop}. A tow that starts while you still close pushes both ships off course.",
  wiki_path = "wiki/flight-autopilot#manual-flight",
  practice = "my_mod/drill_towing",
  field_notes = ["Match the other ship's velocity before you start a tow."],
}
```

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | Stable key, overlay key, and progress key. Prefix new IDs with your mod ID. |
| `category` | category | required | Handbook group; see [Categories](#categories). |
| `order` | integer | required | Position within the category (ties break on `id`). |
| `title` | string | required | Row label and lesson heading. |
| `media` | media | required | Still image or sprite sheet loop; see [Media](#media). |
| `body` | string | required | Lesson text, up to 120 words; see [Body](#body). Insert key bindings with [key tokens](../actions/#keys-in-a-message). |
| `actions` | list of strings | `[]` | Action names whose current bindings render as chips below the text (for actions without a key token in `body`). |
| `wiki_path` | string | required | Wiki path without a leading slash (such as `wiki/flight-autopilot`), with an optional heading anchor. |
| `practice` | optional string | `none` | A [`role = lesson`](../scenarios/#roles) scenario launched by the Practice button. |
| `proven_by` | list of strings | `[]` | Scenarios whose Victory completes the lesson; see [Completion](#completion). |
| `field_notes` | list of strings | `[]` | Short facts drawn from this lesson; see [Field notes](#field-notes). |

## Categories

The handbook has 14 fixed categories in this order. Mods add lessons to these categories and cannot add new categories.

| category | what belongs in it |
|---|---|
| `start_here` | What the game is and how to read the screen. |
| `basic_flight` | Camera, thruster, and STOP, GOTO, and ORBIT orders. |
| `advanced_flight` | Roll, RCS, matching speed, and docking. |
| `mining` | Mining ore from asteroids and picking up cargo. |
| `combat` | Combat markers, target locks, and firing weapons. |
| `advanced_combat` | Targeting sections, torpedoes, point defense, railguns, and cover. |
| `shipbuilding` | The Ship editor and what ship sections do. |
| `map_and_jobs` | The Map and Jobs panes. |
| `inventory` | The Inventory pane: cargo, crafting, and trading. |
| `hull` | The Hull pane: repairs, refit, and weapon keybinds. |
| `research` | The Research pane. |
| `stations` | The Stations, Production, and Ships panes. |
| `factions` | The Factions pane. |
| `settings` | Controls, graphics, audio, and mods. |

An empty category hides its header.

## Body

The body is a small part of Markdown:

| write | to get |
|---|---|
| a blank line | A new paragraph. |
| `**words**` | Words that stand out. |
| `` `words` `` | A command or an input, as you type it. |
| `- words` | A bullet list, one item per line. |
| `1. words` | A numbered list, one step per line, numbered in order. |

Key tokens work in all of them. Put a blank line before and after a list. Lint reports an error for other Markdown: headings, tables, quotes, links, pictures, code blocks, nested lists, italics, lines across the page, and `` `words` `` inside `**words**`.

## Media

Each lesson requires either a still image or a sprite sheet loop.

Still image:

```nova
media = image(
  image = "self://training/towing.png",
  alt = "a tug closing on a drifting ship",
)
```

Sprite sheet loop:

```nova
media = loop(
  sheet = "self://training/towing.png",
  columns = 4,
  rows = 3,
  frames = 12,
  frames_per_second = 12,
  alt = "a tug closing on a drifting ship and matching its velocity",
)
```

| field | type | meaning |
|---|---|---|
| `image` / `sheet` | asset ref | A 2D PNG referenced with `self://` or `dep://` and listed in the bundle's `resources`. |
| `columns`, `rows` | integer | Grid dimensions; the sheet's pixel dimensions must divide evenly. |
| `frames` | integer | Number of frames played left to right, top to bottom (at most `columns * rows`). |
| `frames_per_second` | number | Playback rate, above zero. |
| `alt` | string | Description shown while the image loads or if it cannot render. |

Sprite sheets load through the normal texture pipeline on both desktop and web builds without a video decoder. Lint reports an error if the sheet pixel dimensions do not divide evenly by `columns` and `rows`.

## Practice

The Practice button launches the scenario named in `practice` through the same launch path as the Scenarios menu.

The practice scenario must declare [`role = lesson`](../scenarios/#roles). Naming a chapter or backdrop is a lint error. Give each lesson its own focused practice scenario teaching one skill.

Trigger Victory from a player action rather than a timer. There is an [event](../events/) for stopping, matching speed, orbiting, trading, crafting, repairing, rebinding a weapon, and hiring an escort.

Enable only the controls the lesson teaches, list them in the scenario's [`keys`](../scenarios/#fields), explain the task via dialogue, highlight the active key chip, and end with an outcome banner that allows retrying. See the [practice-range contract](../scenarios/#roles).

Leaving the practice scenario opens the handbook on its lesson again. Pressing Practice does not mark the lesson done; winning a scenario in `proven_by` does (see [Completion](#completion)). Omit `practice` or set `practice = none` when a lesson has no practice scenario.

## Completion

A lesson has one mark, **done**. With `proven_by`, the lesson is done when the player wins a scenario listed there; to read it is not enough. With an empty `proven_by`, it is done when the player reads it.

## Field notes

A field note summarizes one fact from its lesson for the menu card and loading screen. The menu card links back to its lesson.

Write each note as one sentence that fits in two lines of 64 characters; lint rejects longer notes. Name the action rather than a key, and do not use key tokens because the loading screen has no binding table.

<a id="overlay"></a>
## Replace a base lesson

Use a new `id` to add a lesson, or reuse an existing `id` to replace the entire lesson.

Because player progress is stored by lesson ID, reuse a base lesson ID only when replacing it with a version that teaches the same skill; use a new ID for a different topic.

<a id="check-it"></a>
## Check the lesson with lint

```sh
nix develop --command cargo run content lint --target path/to/your-mod
```

Lint reports errors for blank required fields, bodies over 120 words, Markdown that the handbook does not draw, sprite sheet grids that do not divide evenly, field notes that exceed two lines of 64 characters, and `practice` IDs that do not resolve to a lesson scenario. It also warns about practice scenarios that no lesson references.
