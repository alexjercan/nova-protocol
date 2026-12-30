# Settings

Open **Settings** from the main menu or the pause menu to change audio, graphics, controls, and interface options. All settings save automatically (to a config file on desktop and to browser storage on web).

<figure class="figure">
    <!-- Capture: assets/wiki-settings.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-settings.png</span>
        <span class="figure__placeholder-note">The Settings window open on the Audio tab with the Sound switch, four volume sliders and the Back button.</span>
    </div>
    <figcaption class="figure__caption">The Settings menu is available from both the main menu and the pause menu.</figcaption>
</figure>

## Audio

**Sound** turns all game sound off or on. The sliders keep their places while it is off.

Four volume sliders adjust sound levels live in even decibel steps:

| Slider | Controls |
| --- | --- |
| Master | Overall game volume (multiplies the other three sliders) |
| Interface | Menu clicks, HUD alerts, editor sounds, and flight computer cues |
| Effects | Thrusters, weapons, impacts, and asteroid sounds |
| Music | Background music (0% mutes music) |

Hovering and clicking buttons plays Interface sounds; refused actions play an error buzz. The NOVA COMMANDS console also has its own **SND** switch.

## Music

Music tracks switch automatically based on the highest-priority active state:

| State | Condition | Tracks |
| --- | --- | --- |
| Silence | Initial load, Mod Editor, Mod Hub | None |
| Menu | Main menu | Exploration Theme |
| Scenario track | A story moment plays its own track | Scenario track |
| Scenario playlist | A scenario sets its music | Selected tracks or silence |
| Combat | Weapon fire hits between your ship and an enemy (lasts 15 s after last hit) | Intense Electronic Action Soundtrack, The Hunter |
| Enemies near | An enemy holds a lock on you for 2 s or attacks you (lasts 10 s after ending) | Unseen, Unknown |
| Docked | Docked at a station | Ambient Soundtrack, Hidden Nebula |
| Cruise | Normal flight | Stellar Cruise, Little Blue Speck, Uncharted |

| Transition | Behavior |
| --- | --- |
| Into combat | 1.5 s fade |
| Combat to enemies near | 5 s fade |
| Other state changes | 3–4 s fade |
| Pause menu, NOVA COMMANDS, debug window | Music lowers by 8 dB |
| Tab interface | No volume change |

Practice lessons can start a selected track or stay silent. A lesson can keep its own music or silence during combat. Retrying after defeat keeps the current track playing.

Cruise tracks pause 30–120 s between songs, and docked tracks pause 10–30 s. Combat tracks start immediately. When returning to cruise or docked, the current song finishes a short wait (10–40 s) before fading into the next state.

<details class="explain">
<summary>Show explanation</summary>

Mods can add tracks with `music_track` and set a [scenario playlist](../../create/scenarios/#scenario-music), and control individual tracks with `PlayMusic` and `StopMusic` (see [Mod files](../../create/mod-files/#music-tracks) and [Actions](../../create/actions/#playmusic)). Full music credits are included in `credits/CREDITS.md`.

</details>

## Graphics quality

Choose **Low**, **Medium**, or **High** from **Preset**, or adjust individual options (which switches Preset to **Custom**). Changes apply immediately. Torpedo trails last 1.5 s on High, 0.75 s on Medium, and off on Low (or 0.75 s on Custom when Particles are On).

| Setting | Options | Effect |
| --- | --- | --- |
| Preset | Low, Medium, High, Custom | Sets all four options below at once |
| Particles | Off, On | Weapon bursts, hit sparks, and railgun wake |
| Resolution | 50%, 70%, 85%, 100% | 3D render scale (HUD and menus stay at full sharpness) |
| Flash lights | Off, 3, 6 | Max simultaneous explosion/slug lights (Off also disables station port beacons) |
| Camera shake | Off, On | Screen shake on hits and explosions |

| Preset | Camera shake | Flash lights | Particles | Resolution |
| --- | --- | --- | --- | --- |
| High | On | 6 | On | 100% |
| Medium | Off | 3 | On | 100% |
| Low | Off | Off | Off | 70% |

## Window

On desktop, the game defaults to **borderless fullscreen** and can switch to **Windowed** (minimum size **640×600**). **VSync** defaults to On to prevent tearing; turning it Off reduces input latency. The web build fits the browser canvas and omits window/VSync options. Press <kbd>Esc</kbd> (gamepad <kbd>B</kbd>) to close Settings.

## Pause when unfocused

By default, switching to another window leaves the game running. Turn **Pause when unfocused** to **On** (under **Focus** on the Graphics tab) to open the pause menu automatically when the game loses focus.

## Controls

<figure class="figure">
    <!-- Capture: assets/wiki-controls.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-controls.png</span>
        <span class="figure__placeholder-note">The Controls tab showing the FLIGHT group with keyboard and gamepad columns.</span>
    </div>
    <figcaption class="figure__caption">Controls are grouped by screen with keyboard and gamepad bindings side by side.</figcaption>
</figure>

Use the **Controls** tab to rebind keys across nine groups (`FLIGHT`, `TARGETING`, `CAMERA`, `SCENARIO`, `SYSTEM`, `INTERFACE`, `MAP`, `HULL`, `INVENTORY`). See [Keybinds](../keybinds/) for the full default list.

Click any binding chip and press the new key, mouse button, or gamepad button. Press <kbd>Esc</kbd> to cancel. **Reset Defaults** restores all bindings after confirmation. Conflicting keys in the same active context are rejected with a red highlight; keys can be shared across screens that are never active at the same time (such as <kbd>G</kbd> for GOTO in flight and the mates overlay in Hull). <kbd>Esc</kbd> and the gamepad pause chord are read-only, and <kbd>Left Mouse</kbd> is reserved for pointer clicks. Per-ship weapon, thruster, and mining beam keys are bound in the Ship Editor or Hull pane.

<a id="mouse"></a>
### Mouse sensitivity

The **MOUSE** group provides three sensitivity sliders and **Invert Y** (changes apply immediately from the pause menu):

| Slider | Range | Default | Controls |
| --- | --- | --- | --- |
| Look | 100–300% | 200% | Ship steering, free look, and turret aim |
| RCS | 100–500% | 100% | Mouse RCS docking translation |
| Free Camera | 100–300% | 200% | Free camera look |

**Invert Y** reverses vertical pitch for ship steering, free look, and turret aim (does not invert Free Camera or RCS).

## Interface

| Setting | Options | Effect |
| --- | --- | --- |
| Theme | Phosphor, Hardware, or mod themes | Visual theme for all panels and readouts (invalid mod themes fall back to Phosphor) |
| UI scale | 75%, 100%, 125%, 150% | Scales interface panel size |
| Status bar | Off, On | Shows the FPS and game version in the flight HUD. Defaults to Off. |
| Keybind ribbon | Auto, Shown, Off | Controls when the bottom [keybind ribbon](../hud/#keybind-dock) appears |
| Next message | Auto, On key | Advances [dialogue messages](../hud/#comms-and-objectives) automatically or waits for <kbd>Enter</kbd> |
| World in Tab | Runs, Stops | Keeps world time running or pauses it while [Tab](../interface/) is open |
| Training prompt | On, Off | Shows or hides the Start the story prompt on the main menu |
| Field notes | On, Off | Shows or hides the handbook hint card on the main menu |
