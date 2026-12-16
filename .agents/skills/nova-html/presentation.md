# Presentation and delivery

## Reference

The approved visual reference is `tasks/20261214-115551/refurbishment-design.html`.
Read the current copy, not an earlier screenshot. Its `.review` and `main`
styles are for readers; `.game` styles only the prototype. The embedded Strip
frame and its caption show which pixels came from the running game. For new UI
work, match the relevant current capture; this particular inventory geometry is
not a universal layout. Where a capture differs from the example tokens, use the
capture and its runtime theme as evidence.

| Role | Article and review | Game mock |
| --- | --- | --- |
| Canvas and surfaces | `#03060b` canvas, `#0d1914` review controls, `#284637` article rules | `#03060b` canvas, `#001304` face, `#001505` panel inset; square one-pixel frames `#092d15`, dividers `#0b4222`, row rules `#06220f` |
| Text | `#e2ebe5` at 15px/1.53 system sans; `#a2b8ab` muted; pale `#b9ffc9` links; short mono labels | Shipped Iosevka Term at 13px/1.2, with compact 11px labels. `#36ff79` active, `#19a64f` dim, `#b9ffc9` row ink |
| Emphasis | Large tight sans headings, restrained green eyebrow, `#4de6ff` focus ring; no article glow | `#ffb84a` work/caution, `#ff4e42` shortage, `#4de6ff` navigation accent; an inverted `#04140a` on `#36ff79` primary like the reference, not a page-wide glow |

Use a centered article of at most 72rem, prose near 70ch, flat rules, square
controls, and a single column on a narrow screen. Preserve visible labels as
well as color. Keep test rigs outside the mock. The `.game-mock` CSS scope has
only a palette and text treatment; it does not draw game chrome. Match actual
frames before adding local geometry for a proposal. Do not copy game capture
pixels into article-only controls.

## Evidence and comparisons

- Identify the revision/build, scenario or seed, state, viewport and artifact.
  Record crops and annotations; retain the unaltered original in durable evidence.
  Use permission-cleared local assets and keep any required credits or notices.
- Label each side separately. A measured baseline and a proposed after view can
  share a comparison but not a proof status. Align both images to the same
  dimensions and origin. Give each a descriptive `alt` and caption. Use separate
  figures for different camera angles, crops, or layouts that cannot align.
- Keep the main claim and the significant differences in text. A screenshot does
  not prove performance, and a fixture value does not become a measurement.
  Give measured numbers units, method and conditions; list missing proof.
- The comparison uses a standard labeled range and leaves both complete figures
  available in native disclosure. Without JS the figures are expanded and the
  slider is hidden. Give every comparison its own range ID and associated label
  and descriptions. The script activates only when both images load and match.

## Build and hand off offline

From the repository root, copy these sources into the report's durable source
folder of choice. `design` below is an example path, not a required location:

```fish
set skill .agents/skills/nova-html
mkdir -p design
cp $skill/report.html $skill/report.css $skill/report.js $skill/before.svg $skill/after.svg design/
# Edit report.html and replace the example artwork. Keep images in design/.
python3 $skill/bundle.py design/report.html design/standalone.html
```

Open `standalone.html` directly in the browser. The Python 3.9+ standard library
bundler inlines CSS and JS and converts local `<img src="...">` files to data
URLs. Keep the template's stylesheet and script tags and policy marker. Paths
are relative to the HTML; only files within the source folder can be embedded.
Use PNG, JPEG, WebP, or SVG. There is deliberately no `srcset`, external media,
CSS import, or module loader. For responsive crops use separate figures or
inline each source and verify the result independently. Navigation should use
local fragments. Spell out provenance as text instead of linking a transient
file. The output path must not already exist. The output does not need the
source folder or network.

Use `--game-font` for game-faithful mocks if the capture alone is not enough:

```fish
python3 $skill/bundle.py --game-font design/report.html design/standalone-font.html
```

It embeds Nova's unchanged `assets/fonts/SGr-IosevkaTerm-Medium.ttf` and the
copyright and SIL OFL notice from `credits/licenses/Iosevka_OFL-1.1.md` in the
HTML source. This adds about 14 MB. Without the option, labels and mock text
fall back to `ui-monospace`, then `monospace`; article text stays system sans.
For exact visual review, inspect the font-embedded output. Do not pull fonts,
icons, styles, or scripts from a CDN. Do not depend on `/tmp` for any delivered
report assets.

Verify the final HTML from a separate location with no sidecars. In an isolated
headless Chromium profile, inspect wide and 320px screenshots, including the
narrow table and both static figures. Tab to the range and operate it with
arrows and Home/End. Disable JS and confirm both captions and both complete
figures remain available. Confirm asset loads, no external requests, and
`document.documentElement.scrollWidth <= document.documentElement.clientWidth`.
Keep the rendered evidence distinct from any game runtime evidence.
