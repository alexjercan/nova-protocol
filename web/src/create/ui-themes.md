# UI themes for mods

A `UiTheme` defines the visual appearance of the game interface: menus, Settings, the pause screen, the shipyard, HUD frames, and every control on them. The base game ships two themes (`base/phosphor` and `base/hardware`), and a mod can add more by declaring new ids.

A UI theme is data only. It sets colors, two corner radii, and per-control visual styles. Because it contains no code, an invalid theme is caught by `content lint` instead of crashing the game.

This page is the field-by-field theme reference. For general RON spelling rules such as double parentheses, `Some(...)`, and asset schemes, see [RON spelling rules](../reference/#ron-spelling).

<a id="what-a-theme-can-and-cannot-change"></a>
## What a theme can and cannot change

A UI theme controls:

- foreground, background, and border colors;
- corner radii;
- solid, linear, and radial fills;
- glows and drop shadows;
- slider style (discrete blocks or continuous fill);
- checkbox size, border width, corner radius, and check mark shape;
- progress ring stroke width (overall ring size stays fixed).

A theme does not control screen layout. It cannot change positions, control sizes, border widths (except checkboxes), padding, gaps, flex or grid rules, z-order, visibility, pointer behavior, or font sizes. Every control keeps the same height and alignment across themes, and a checkbox scales within its existing row height.

A theme also does not change gameplay marker colors. Hostile reticles, ally markers, navigation indicators, and objective accents are fixed in game code.

## The UiTheme item

Declare a `UiTheme` in any `*.content.ron` file alongside items such as campaigns and ship presentations:

```ron
[
    UiTheme((
        id: "my-mod/amber",
        name: "Amber CRT",
        inherit: Some("base/phosphor"),
        palette: (
            text: "#ffb84a",
            text_secondary: "#c98a28",
            text_body: "#ffe6bd",
        ),
        metrics: None,
        roles: (
            badge: Some((
                border_alpha: 0.4,
                fill_alpha: 0.06,
            )),
        ),
    )),
]
```

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | Unique theme id used for overlays, Settings persistence, and `inherit`. Prefix new ids with your mod id. |
| `name` | string | required | Display name shown in Settings. |
| `inherit` | `Option` string | required | Parent theme id, or `None` for a root theme. See [Inheritance](#inheritance). |
| `palette` | palette | `()` | Named color set using six-digit `#rrggbb` hex values. See [Palette](#palette). |
| `metrics` | `Option` metrics | required | Corner radii, or `None` to inherit from the parent. See [Metrics](#metrics). |
| `roles` | roles | `()` | Per-control visual definitions. See [Roles](#roles). |

Unknown fields cause a parse error that names the invalid field and lists the valid field names.

## Palette

All themes use the same set of semantic color names. Screens, role tables, and the Mod Editor swatch grid select colors by these names:

| color | purpose |
|---|---|
| `text` | Main text, titles, glyphs, and terminal-style lines. |
| `text_body` | Body text. |
| `text_secondary` | Secondary text and idle fills. |
| `text_muted` | Labels, section headings, tags, and divider lines. |
| `text_hover` | Control label on hover. |
| `text_inverse` | Icons and text on a lit fill such as a selected control or checked box. |
| `surface` | Main panel and screen background. |
| `surface_sunken` | Recessed surfaces such as pressed controls and unchecked boxes. |
| `surface_raised` | Raised surfaces such as selected rows. |
| `surface_lit` | Lit top edge of a raised surface, divider lines, and scroll thumbs. |
| `surface_hover` | Control surface on hover. |
| `surface_hover_light` | Light top edge of `surface_hover`. |
| `surface_hover_dark` | Shaded bottom edge of `surface_hover`. |
| `background` | Deepest background behind interface panels. |
| `border` | Dark outline around a raised surface. |
| `accent` | Selection, keycaps, and warnings. |
| `accent_light` | Bright variant of `accent`. |
| `accent_dark` | Dark variant of `accent`. |
| `nominal` | Healthy, active, or passed status such as a passed check or enabled dependency. |
| `nominal_light` | Bright variant of `nominal`. |
| `nominal_dark` | Dark variant of `nominal`. |
| `danger` | Destructive actions and faults. |
| `danger_text` | Text on or beside a danger control. |
| `danger_face` | Surface of a danger control. |
| `danger_face_dark` | Shaded edge of `danger_face`. |
| `info` | Neutral information such as ammunition counts and comms lines. |
| `nav` | Player-owned stations and ships, routes, and the player ship marker. |
| `research` | Research bonuses, unlocks, planets, and planet sectors on the Map. |
| `control_off` | Knob color of an off toggle switch. |
| `highlight` | Light overlays and high-contrast labels. |
| `shadow` | Drop shadows and dark recessed backgrounds. |

A root theme must define every palette color. A derived theme defines only the colors it changes and inherits the rest from the nearest ancestor that sets them.

The palette key list is fixed. Using an unknown color name in `palette` or `Variable(...)` causes a parse error that lists the valid names.

`nominal` is separate from `text` so a theme can use light neutral text on general controls while keeping green for active status indicators such as an ONLINE badge.

Set your own `text`, `surface`, and `background` colors when creating a distinct theme, because screens paint shared areas directly from those palette keys.

## Metrics

Two numbers set the corner radii across the interface:

```ron
metrics: Some((
    radius: 2.0,
    panel_radius: 2.0,
)),
```

| field | meaning |
|---|---|
| `radius` | Control corner radius (`0.0` in Phosphor, `2.0` in Hardware). |
| `panel_radius` | Panel corner radius (`0.0` in Phosphor, `2.0` in Hardware). |

`metrics: None` inherits both radii from the nearest ancestor that defines them. A root theme must define `metrics`.

Buttons, text fields, chips, tags, HUD boxes, cards, windows, and modals all take `radius` or `panel_radius` from the active theme. Round elements such as dots, pips, and rings keep their own radius. The `;` command console keeps its fixed CRT appearance in all themes.

<a id="colours"></a>
## Role colors and alpha

Every color inside a role table specifies a `value` and an optional `alpha`:

```ron
border: (
    value: Variable(text),
    alpha: 0.4,
),
text: (
    value: Literal("#ffd9d5"),
),
```

| field | meaning |
|---|---|
| `value` | `Variable(name)` reads a palette color by name, or `Literal("#rrggbb")` sets a fixed color. |
| `alpha` | Opacity from `0.0` to `1.0` (defaults to opaque). Replaces the source alpha directly, matching CSS `rgba` opacity (for example, `rgba(54,255,121,.05)` uses `alpha: 0.05`). |

Use `alpha: 0.0` for transparent paint.

### Fills

A surface fill uses `Solid`, `Linear`, or `Radial`:

```ron
fill: Solid((value: Variable(surface))),

fill: Linear(
    base: (value: Variable(surface)),
    degrees: 180.0,
    stops: [
        (color: (value: Variable(highlight), alpha: 0.06), percent: 0.0),
        (color: (value: Variable(shadow), alpha: 0.18), percent: 100.0),
    ],
),

fill: Radial(
    base: (value: Variable(surface)),
    anchor: Top,
    stops: [
        (color: (value: Variable(text), alpha: 0.05), percent: 0.0),
        (color: (value: Variable(shadow), alpha: 0.0), percent: 70.0),
    ],
),
```

`Linear` takes an angle in degrees (`180.0` runs top to bottom). `Radial` takes `anchor: Top` or `anchor: Center` and extends to the farthest side.

Both gradient forms require an explicit `base` color painted underneath the gradient stops.

### Effects

Set `effect` to a glow or drop shadow, or `None` for no effect:

```ron
effect: Some((
    color: (value: Variable(text), alpha: 0.25),
    offset_y: 0.0,
    blur: 12.0,
)),
```

Use a non-zero `offset_y` with a dark color for a drop shadow, or `offset_y: 0.0` with a colored tint for a glow. `blur` uses the same pixel radius as CSS `box-shadow`.

## Roles

The UI defines 27 control roles. Each role is an `Option`: `None` inherits the whole role from the parent, and a root theme must define every role.

| role | what it paints | states |
|---|---|---|
| `button` | Neutral button. | `normal`, `hovered`, `pressed`, `selected`, `selected_pressed`, `disabled` |
| `button_primary` | Primary call-to-action button. | the same six |
| `button_danger` | Destructive action button. | the same six |
| `button_nominal` | Positive confirmation button, such as an armed Confirm. | the same six |
| `button_ghost` | Border-only button. | the same six |
| `panel` | Bordered panel surface. | one surface |
| `panel_head` | Panel header band: `border`, `title`, `rule`, `tag`, `tag_border`. | one band |
| `list_row` | List row background. | `normal`, `hovered`, `selected` |
| `segmented` | Recessed container of a segmented control (fill and corner; options draw the borders). | one surface |
| `slider_track` | Slider track. See [Shape](#shape). | one track |
| `text_field` | Text input field plus `placeholder` color. Selects and color swatches reuse its idle and hover frames. | `normal`, `hovered`, `focused`, `error` |
| `checkbox` | Checkbox box and mark. See [Shape](#shape). | `off`, `off_hovered`, `on`, `on_hovered` |
| `toggle` | Toggle switch track and knob, plus `radius` and `knob_radius`. | `off`, `on` |
| `badge` | Status tag. See [Shape](#shape). | two alphas |
| `scroll_bar` | Scrollbar `track` and `thumb`. | two colors |
| `key_chip` | Keycap chip. | one state |
| `separator` | Horizontal divider rule between sections. | one color |
| `state_chip` | State indicator dot and label, plus `pip_radius` (`0.0` square, `3.0` round for a 6 px dot). Each state sets `pip`, `pip_effect`, and `word`. | `working`, `waiting`, `fault`, `nav`, `off` |
| `icon_button` | Icon-only close or delete button: `rest` and `disabled` glyph colors, `hover_fill_alpha`, `press_fill_alpha`, and `radius`. Lint requires `disabled` to use the `rest` color at 0.5 to 0.7 of its alpha. | one table |
| `ring` | Outline on a plain clickable box: `hover`, `press`. | two colors |
| `progress_ring` | Clockwise radial progress ring (such as target lock progress): `color` and `stroke` width in logical pixels (greater than `0`). Overall size stays fixed. | one color, one width |
| `recipe` | Recipe card: `card`, `need`, `need_short`, and `out` surfaces; `arrow`, `arrow_run`, `arrow_run_effect`, `arrow_head`; and `gain_track`, `gain_base`, `gain_add`. | four surfaces, seven colors |
| `rules` | Thin pane divider lines: `table_head`, `block`, `divider`. | three colors |
| `table` | Data table `dim` text color for empty or placeholder cells such as `-`. Selection and dimming affect it like other cells. | one color |
| `card` | Inspector `card` and `preview` frame around a selection icon. | two surfaces |
| `meter` | Progress bar `track_alpha` on the empty track. | one alpha |
| `scrim` | Dark overlay behind a modal. | one color |

A control state sets `fill`, `border`, `text`, and `effect`:

```ron
normal: (
    fill: Solid((value: Variable(text), alpha: 0.05)),
    border: (value: Variable(text), alpha: 0.4),
    text: (value: Variable(text)),
    effect: None,
),
```

When you declare a role, you must define every state in that role. Individual states cannot be inherited separately.

`panel`, `segmented`, `slider_track` surface, `recipe` surfaces, `card` surfaces, and `toggle` track accept `radius: Option<f32>`. Setting `None` uses `panel_radius` for `panel` and `radius` for the other surfaces. `checkbox` and `icon_button` require an explicit `radius: f32`.

Both base themes leave all optional surface `radius` overrides as `None`. Phosphor uses `knob_radius: 0.0` on toggles, and Hardware uses `knob_radius: 2.0`.

`list_row` has no text color field because the icons, badges, and text inside a row use their own theme roles.

## Shape

Sliders, badges, and checkboxes also configure their visual shape.

**Slider track:** Choose either discrete `Blocks` or a continuous `Fill`:

```ron
slider_track: Some((
    surface: (
        fill: Solid((value: Variable(shadow), alpha: 0.5)),
        border: (value: Variable(text), alpha: 0.32),
        effect: None,
        radius: None,
    ),
    meter: Blocks(segments: 24, gap: 2.0),
    lit: (value: Variable(text)),
    unlit: (value: Variable(text), alpha: 0.16),
)),
```

`meter: Fill(min_width: 4.0)` draws a continuous bar. Any non-zero value draws at least `min_width` pixels so small values remain visible. Lint rejects `min_width < 0` and `Blocks` with `segments: 0`. Track height stays fixed across themes.

**Badge:** A status tag has fixed height. Setting both alphas to `0.0` renders bare text; setting either above `0.0` renders a framed chip:

```ron
badge: Some((
    border_alpha: 0.0,
    fill_alpha: 0.0,
)),
```

A badge's color comes from its semantic status (`nominal`, `accent`, or `danger` in the palette), so the role configures only the border and fill alphas.

**Checkbox:** Defines `size`, `border_width`, `radius`, and `mark` (`Square` or `Glyph`):

```ron
checkbox: Some((
    size: 14.0,
    border_width: 1.0,
    radius: 0.0,
    mark: Square(inset: 2.0, radius: 0.0),
    off: (
        face: Solid((value: Variable(text), alpha: 0.035)),
        border: (value: Variable(text), alpha: 0.4),
        effect: None,
        mark: (value: Variable(text), alpha: 0.0),
        mark_effect: None,
    ),
    off_hovered: ( ... ),
    on: ( ... ),
    on_hovered: ( ... ),
)),
```

`mark: Glyph(glyph: "x", size: 12.0)` draws a text character instead of a square. Each state paints `face`, `border`, `effect`, `mark`, and `mark_effect` (a mark with `alpha: 0.0` is hidden).

Lint rejects checkboxes whose border and inset leave a square mark under 2 px, whose corner radius exceeds half the box size, whose glyph is empty, or whose checked mark is invisible or identical to the unchecked mark.

## Inheritance

`inherit: None` declares a root theme, which must define all 27 [roles](#roles), every palette color, and `metrics`.

`inherit: Some("base/phosphor")` declares a derived theme. Any omitted palette color or `None` role is inherited from the parent chain. Overriding a role replaces the entire role rather than merging individual states.

Inheritance chains can be any depth. Lint and load reject:

- an `inherit` id that no visible bundle defines;
- an inheritance cycle;
- a theme whose chain leaves any role, palette color, or `metrics` undefined;
- an invalid hex color;
- a `disabled` button state whose text alpha is more than half its `normal` text alpha, or that uses a gradient fill or effect.

A theme can inherit from base themes, themes in the same bundle, or themes in bundles listed in `meta.dependencies`. Because `base` is an implicit dependency, inheriting from `base/phosphor` requires no dependency entry.

## Restyling a base theme

Declaring `id: "base/phosphor"` replaces the base Phosphor theme in place instead of adding a new entry. The theme keeps its position in the Settings list. When multiple enabled mods override the same theme id, the later-loaded mod wins.

## What the player sees

Settings lists every theme from enabled mods by `name` in registration order. Selecting a theme saves its `id` and repaints the interface immediately without restarting.

Enabling a new mod does not change the player's active theme. If the player disables the mod that provided their selected theme, the game falls back to `base/phosphor` and displays a notice beside the theme selector.

## Check it

```sh
nix develop --command cargo run content lint --target path/to/your-mod
```

`content lint` resolves every theme in the bundle against all visible parent themes and rejects unknown parents, cycles, missing roles or palette colors, and invalid hex values. Unknown color names fail earlier during RON parsing.

Launch the game and open Settings to inspect the rendered theme visually.
