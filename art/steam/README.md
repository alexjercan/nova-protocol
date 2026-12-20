# Steam store page: the upload sheet

Everything that goes on the page, in the order it uploads, with the copy in a
form you can paste. The trailer, screenshots, loops and capsules beside this
document are the files that upload. `store-preview.html` does not upload.

The Steam page itself does not exist yet. Steamworks onboarding and the Steam
Direct credit are open, and the app ID is what unlocks every upload below.

Open [the local store-page replica](store-preview.html) to show the layout to
people before upload. It uses the assets in this folder, not an uploaded Steam
HTML page. Its screenshot strip needs JavaScript; its Inter font needs access
to Google Fonts, but local system fonts are the fallback when offline. The
outbound link labels are not clickable until the store URLs are set. The
preview is not a substitute for the paste-ready fields below. Developer and
publisher are shown as unconfirmed in the replica: the owner must decide their
Steamworks account name before upload.

The separate build sheet holds the asset audit against the Zukowski checklist
and the evidence behind each decision:
<https://claude.ai/code/artifact/28e31b1f-cdf0-45fa-b141-af88fa11973e>.
The copy and tags were rewritten for the open world from the v0.14 sheet
(`projects/nova-v014-store/` in the content-machine repository). The trailer,
screenshots, description loops, capsules and logo were reshot on Nova
commit `8db6e62def24c9299e6e57db282e2c3f69d2eab9` (master after v0.18.0) by
`projects/nova-v019-trailer/` and `projects/nova-v019-store/` there; its
`pack.py` writes this folder's layout with a checksum manifest. Every upload
field is written out below, so this document stands on its own if the link
does not.

## Upload order

1. `trailer.mp4`. 60.35 s, 1920x1080 at 60 fps, H.264 / AAC. Set it to lead
   the carousel. It opens on combat, walks the open world (BUILD, EXPLORE,
   SALVAGE, FIGHT) and ends on a capital ship shot apart by torpedoes.
2. `screenshots/`, all ten, in the numbered order. Each one is a native
   capture from its own scene (`store-hud-combat`, `store-interface`,
   `store-flight`, `store-scenery` in the content-machine capsule), not a frame
   cut from the trailer. Four show the TAB interface (`ui-*`), four show
   gameplay under the full player HUD (`hud-*`), two are scenery. The first
   four are the hover tooltip, so they carry one of each: a fight under the
   HUD, a world, the Map and a combat lock. Do not reorder them.
3. `loops/`, seven GIFs and six banner PNGs, into the app's Extras image area.
   The description body references them by the tokens below.
4. `capsules/`, one file per slot. See the table.
5. The copy fields, below.

Mark these screenshots as suitable for all ages: 02, 03, 05, 06, 07, 08, 10.
The other three show weapons firing or a ship breaking up.

| # | File | What it shows |
| --- | --- | --- |
| 01 | `01-hud-raider-kill.png` | Tracers into a raider off a sand world; the target inset shows the last one going up. |
| 02 | `02-scenery-volcanic.png` | A warship crossing a volcanic world, lava rifts lit, two rocks below. |
| 03 | `03-ui-map.png` | The Map pane: local space around the start ring, a civilian contact picked, its live picture in the panel. |
| 04 | `04-hud-lock.png` | Combat lock on a raider, point defence tracking, the target inset top right. |
| 05 | `05-ui-hull.png` | The Hull pane: the player hull as a schematic, the cargo intake section picked with its stats. |
| 06 | `06-hud-goto.png` | GOTO to a locked station: the flight computer's predicted line weaves through a rock slalom. |
| 07 | `07-scenery-ice-moon.png` | A warship through the rocks, an ice moon behind. |
| 08 | `08-ui-research.png` | The Research pane: the station's tree and queue. |
| 09 | `09-hud-wreck.png` | A raider breaking up in a debris field, the inset on the blast. |
| 10 | `10-ui-inventory.png` | The Inventory pane: the hold, the station market and an item's detail. |
| 11 | `11-hud-goto-weave.png` | Mid-route on GOTO: the ship swings past a rock while the line bends on to the locked station. |

## Short description

    Undock into a living star system. Mine, haul and take jobs, run a station of your own, and fight ships built from sections that come apart one hit at a time.

157 characters. Confirm the live counter before saving.

## Description

Steam's description field is BBCode. Every `{STEAM_APP_IMAGE}` token resolves
once its file is uploaded to the app's Extras area under that exact filename.
Section heads are banner images in the game's own phosphor type
(`banner-*.png`, from `projects/nova-v019-store/banners.py`); each one
carries an `[h2]` twin for readers and search, as large store pages do.

    [b]Nova Protocol is a space sandbox where every ship is built from sections, flies on real thrust, and comes apart one hit at a time.[/b] Undock from your home ring, take a job off the board, and make the system yours.

    [img]{STEAM_APP_IMAGE}/extras/combat.gif[/img]

    [img]{STEAM_APP_IMAGE}/extras/banner-explore.png[/img]
    [h2]Explore a living star system[/h2]
    Every New Game generates a system around you: stations with their own markets and job boards, civilizations with opinions about you, asteroid belts, wrecks and named planets. Traders, miners and patrols fly their own routes whether you watch or not. Long flights bring encounters: a distress call, a supply hail, an ambush, a derelict worth stripping.
    [img]{STEAM_APP_IMAGE}/extras/explore.gif[/img]
    Pick any contact on the Map and press GOTO. The flight computer plots the burn, flips the hull and brakes onto the target, steering round ships, stations and rocks on the way.
    [img]{STEAM_APP_IMAGE}/extras/flight.gif[/img]

    [img]{STEAM_APP_IMAGE}/extras/banner-salvage.png[/img]
    [h2]Mine. Haul. Sell.[/h2]
    Cut ore out of the belt with a mining beam and pull the canisters in through your cargo intake. Refine it into plate on board, craft parts, ammunition and repair kits, or sell it where the market wants it. A destroyed ship spills what it carried, so every fight is a salvage job afterwards.
    [img]{STEAM_APP_IMAGE}/extras/salvage.gif[/img]

    [img]{STEAM_APP_IMAGE}/extras/banner-command.png[/img]
    [h2]Run it all from one screen[/h2]
    Press TAB and the whole game is one interface: a 3D Map of local space and your chart of sectors, a schematic of your hull to repair section by section, your hold and its Craft queue, the job board, ships for hire, stations, production, a research tree and the factions you have met.
    Earn enough and buy a station from an ally, or claim a wreck and make it one. It keeps books, runs production and sends out its own miners, traders and patrols. Switch to it, and you fly the station.
    [img]{STEAM_APP_IMAGE}/extras/command.gif[/img]

    [img]{STEAM_APP_IMAGE}/extras/banner-build.png[/img]
    [h2]Ships made of sections[/h2]
    Every hull is a stack of sections: hull, thrusters, flight computers, turrets, torpedo tubes, cargo intakes, mining beams. Every section is mass the drive has to move, and every section can be shot off. Refit at a station, design your own in the editor, and meet generated ships and stations built from the same parts.
    [img]{STEAM_APP_IMAGE}/extras/build.gif[/img]

    [img]{STEAM_APP_IMAGE}/extras/banner-fight.png[/img]
    [h2]Lock. Fire. Break them.[/h2]
    Hold the radar to lock a target, raise weapons, and the HUD brackets it with a live camera inset. Point defence cannons shred interceptors and swat incoming torpedoes, a charged railgun punches a line through a hull, and torpedoes hunt at long range.
    [img]{STEAM_APP_IMAGE}/extras/combat.gif[/img]
    Damage is physical. Plates spall, machinery sparks, sections sever, and a capital ship stays in the fight until there is not enough of it left.
    [img]{STEAM_APP_IMAGE}/extras/damage.gif[/img]

    [img]{STEAM_APP_IMAGE}/extras/banner-features.png[/img]
    [h2]Key features[/h2]
    [list]
    [*][b]A generated open world[/b]: stations, markets, job boards, civilizations and traffic that runs without you.
    [*][b]Mine, haul, salvage, refine and craft[/b]: from ore to plate to sections, ammunition and repair kits.
    [*][b]A station of your own[/b]: production, research, miners, traders and patrols, and the option to fly it.
    [*][b]Newtonian flight[/b], with a flight computer that flies GOTO, ORBIT and STOP for you.
    [*][b]Section-by-section ships and section-by-section damage[/b].
    [*][b]Point defence, railguns and torpedoes[/b], with lock-on and a live target inset.
    [*][b]One TAB interface[/b] with nine panes, and a quiet HUD that shows what you need when you need it.
    [*][b]Saves that keep the whole world[/b], jobs, crafting and repairs included.
    [*][b]Moddable[/b]: gameplay content is plain text, and the whole source is public on GitHub.
    [*]Single player. Windows, macOS and Linux.
    [/list]

    [h2]Where to play it now[/h2]
    The current build is a free demo on itch.io, and the source is public on GitHub. This page is for a future Steam release; no date and no price are announced.

`combat.gif` appears twice on purpose: once under the hook, so the first
thing below the fold moves, and again under its section. Steam loads it once.

The feature list is not decoration. Valve commonly rejects a page whose
description carries no feature list.

The claims trace to Nova `8db6e62`: `CHANGELOG.md` (encounters, Switch,
station miners, traders and patrols, research, saves), the v0.16.0 to v0.19.0
news posts, and `crates/nova_interface/src/lib.rs` (the nine panes).

## Tags, in order

    Space Sim, Open World, Spaceships, Building, Destruction, Sandbox,
    Physics, Space, Exploration, Mining, Trading, Sci-fi, Simulation, Combat,
    Moddable, Singleplayer

The first five are the hover tooltip and the "More like this" neighbourhood,
so the order matters more than the list does. The v0.14 list was harvested off
Cosmoteer and Space Engineers. Open World moved to second, and Exploration,
Mining and Trading joined, because the page now sells the open world first.
Destruction stays in the first five: it is the differentiator.

Do not add Open Source. It names a licence rather than a sub-genre, and it
appears on neither anchor. The source being public belongs in the description
and the links, where it is a reason to trust the page.

## The other fields

| Field | Value |
| --- | --- |
| Release date | Coming Soon wording. No date, no price. |
| Genres | Simulation, Action. Leave Indie out: Steam seeds the tag cloud from the genres, and the community adds Indie anyway. |
| Supported languages | English, interface and subtitles. Nothing else is translated. |
| Platforms | Windows, macOS, Linux. |
| Mature content survey | No. Answer the free-text box with: this game depicts ships being destroyed in combat; no humans are depicted and no human casualties are shown. |
| Website link | The project site, which already links the itch.io demo and the public GitHub source. |
| Developer / publisher | Owner decision, still open. Must match the Steamworks account name exactly. |

### System requirements

Placeholder, and it must not ship this way. Take the numbers off the actual
v0.14.0 release builds rather than estimating them.

    Minimum
      OS: Windows 10 64-bit, macOS 12, or a 64-bit Linux distribution
      Processor: to be measured
      Memory: to be measured
      Graphics: Vulkan or Metal capable GPU
      Storage: to be measured

## Capsules

Set C, the vista set: a hull, a belt and a world, reshot on the current
graphics. Every plate is stamped with the `e-boot-tag` mark, which is the boot
line over BUILD . EXPLORE . FIGHT . SALVAGE.

| File | Size | Slot |
| --- | --- | --- |
| `capsules/header-capsule.png` | 920x430 | Above the fold on the store page. |
| `capsules/small-capsule.png` | 462x174 | Steam generates 184x69 and 120x45 from this. It carries the bare mark, because nothing under the word survives the reduction. |
| `capsules/main-capsule.png` | 1232x706 | Front page, curator lists, sale rows. |
| `capsules/vertical-capsule.png` | 748x896 | Front-page features, 5:6. |
| `capsules/page-background.png` | 1438x810 | Ambient, sits under the page. No logo, no frame. |
| `capsules/library-capsule.png` | 600x900 | The grid tile in a player's library. |
| `capsules/library-header.png` | 920x430 | The header inside the library. |
| `capsules/library-hero.png` | 3840x1240 | No text at all, which Steam requires. Only the centre 860x380 is safe. |
| `capsules/library-logo.png` | 1280x212 | Logotype only, transparent, sits over the hero. |

`logo/logo-e-boot-tag.png` and `logo/logo-e-boot-bare.png` are the masters at
1280x480 with their margins intact. `capsules/library-logo.png` is the tagged
one trimmed to its own ink, and it is the file that uploads.

## Icons

The e-boot mark cut down to `>N_`, in the same font and phosphor, on an ink
tile. Built by `icon.py` in the content-machine store project.

| File | Size | Field |
| --- | --- | --- |
| `icon/app-icon-184.jpg` | 184x184 | App Icon. Library list and other compact views. |
| `icon/shortcut-icon.ico` | 16 to 256 | Shortcut Icon. Frames of 48 px and down carry only the `N`. |
| `icon/shortcut-icon-512.png` | 512x512 | Shortcut Icon, if the form takes a PNG instead. |
| `icon/shortcut-icon-256.png` | 256x256 | The same, at the smaller size the form allows. |
| `icon/mac-icon.icns` | 16 to 1024 | Mac Icon, the separate macOS field. Frames of 32 px and down carry only the `N`. |
| `icon/linux-icons.zip` | 16 to 512 | Linux Icons: `16x16.png` up to `512x512.png`. Frames of 48 px and down carry only the `N`. |

The game's own executable icon in `build/` is a different mark. The desktop
shortcut Steam creates uses the file uploaded here instead.

## What gets a page rejected

Each of these is a rule the store review enforces, or a limit that silently
truncates.

- Screenshots must be gameplay. No marketing text, no concept art, no logos in
  any carousel image. The capsules exist for that job. The game's own HUD and
  interface panes are gameplay; the banners are not, and stay in the
  description.
- No debug status bar. It carries the build hash and the rig's frame rate.
  Nine shipped stills once went out wearing both.
- 5 MB per image. The largest file here is the 2.6 MB library hero.
- 15 MB for the description field, which counts only what the description body
  loads. That is the seven GIFs and six banners; `pack.py` prints the total and
  fails over 15 MB. Screenshots and capsules upload as store assets and spend
  none of it.
- List the features. See above.

## Not settled

- Steamworks onboarding, and one Steam Direct credit at 100 USD. Everything
  above waits on the app ID.
- Developer and publisher name.
- The system requirement numbers.
- Show the replica page to people who do not know the game before submitting.
  Ask what game it reminds them of and what they think you do in it. Do not ask
  whether they would buy it; that answer is always "ya kinda" and it is worth
  nothing. If the answer to the first question is neither anchor, the tags or
  the first four screenshots are wrong.
- Ask the community to seed the right tags. Worth a line in the v0.14.0 release
  notes and on the itch.io page. It only works once the page is public.
