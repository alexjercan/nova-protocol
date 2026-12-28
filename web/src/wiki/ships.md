# Ships & damage

Every ship is built from modular **sections** mounted on a hull. Each section has its own mass, HP, and function. When a section is destroyed, the ship loses that function while continuing to operate with its remaining sections.

<figure class="figure">
    <!-- Capture: assets/wiki-ships-damage.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-ships-damage.png</span
        >
        <span class="figure__placeholder-note"
            >A damaged ship with missing plating and a severed
            wing section.</span
        >
    </div>
    <figcaption class="figure__caption">
        A ship keeps fighting until its weapons are destroyed. It then
        flees until its thrusters are destroyed too.
    </figcaption>
</figure>

<a id="taking-a-ship-apart"></a>
## Ship destruction and neutralization

### Structural collapse

When a ship's remaining HP drops to **10% or less** of its original maximum HP, the ship **collapses** and breaks apart from the outermost sections inward. Weapons on surviving sections can still fire until their sections detach.

In Open World, a destroyed ship drops up to three cargo canisters containing its remaining cargo plus a share of parts from its lost sections (other scenarios require their own loot rule). Collect dropped canisters with a [cargo intake](../sections/cargo-intake/).

### Neutralization

A ship is **neutralized** when combat damage leaves it with no working weapon and no working thruster. An unarmed ship is neutralized when it loses its last thruster. An armed station is neutralized when it loses its last weapon. A station without weapons cannot be neutralized. The loss of the flight computer does not neutralize a ship. Voluntary removal in Refit does not count as neutralization.

- An armed NPC ship that loses its last weapon flees from its enemy at 150 m/s while it has a working thruster. A disarmed escort stays with the ship that it follows.
- The [target viewfinder](../hud/#target-viewfinder) labels a neutralized ship `WRECK`, and its weapons and point defense stop firing.
- A neutralized enemy ship drops parts from its lost sections; if it has no working docking port, it also drops its cargo into canisters. If it still has a docking port, dock with it to loot its cargo and credits.
- Neutralized NPC ships drop their orders and brake to a stop using their own RCS if they still have a working flight computer and RCS reserve. A ship without a flight computer tumbles, with its spin halving every 8 seconds until dockable.
- Your own ship can return to combat after rebuilding lost sections at a station or calling [SOS rescue](../interface/hull/).

## What damage looks like

Ship sections keep their shape until they reach 0 HP, when they flash, detach, and break into debris:

- **Section cracks and sparks:** Sections develop cracks as their HP drops and glow before destruction. Damaged machinery sparks and damaged thrusters show unsteady exhaust (without losing thrust).
- **Cladding:** Decorative plates mounted over hull sections break off cleanly when destroyed, exposing the hull underneath.
- **Asteroids:** Unlike ships, asteroids carve real craters where hit (see [Shooting asteroids](../combat-weapons/#shooting-rock)).

<a id="generated-ships"></a>
## Open World ships and workers

<!-- Roles and labels: crates/nova_world/src/generation.rs `ShipRoleType`.
     Status: crates/nova_world_base/src/civilizations.rs
     `CivilizationStatusType`, drawn by `CivilizationField::civilization`;
     side (Enemy/Player/Neutral, one chance in three each, drawn apart from
     status): civilizations.rs `allegiance`. Intact or wreck, cargo stock and
     credits: crates/nova_world_base/src/sector_ships.rs `plan_ship`,
     `ship_stock`, `ship_credits`; an intact ship's crew and patrol loop:
     sector_ships.rs `plan_patrol`, clusters.rs `plan_patrols`. Layout from
     the loaded section catalog, including an industrial ship's seeded
     mining beams: crates/nova_world_base/src/ship_layout.rs `generate_ship`
     and `generate_wreck`; role style: ship_parts.rs
     `ShipPartSnapshot::role_style`, authored per palette.
     Palette per civilization: crates/nova_world_base/src/ship_parts.rs
     `ShipPartSnapshot::palette`; base palettes and role tones:
     crates/nova_authoring/src/base_content/palettes.rs; station finish:
     station_layout.rs; palette finish: crates/nova_ship/src/sections/
     faction_palette.rs `SkinLook::finish`. Build doctrine per
     civilization: crates/nova_world_base/src/build_doctrine.rs
     `BuildDoctrine::of`; escort raiders (`ShipSizeType::Budget`) read only
     its cube pattern: ship_layout.rs `Draw::plan`.
     Name, controller, allegiance, crew and lootable wreck:
     crates/nova_world/src/streaming.rs `spawn_sector_ship`. Window:
     crates/nova_world_base/src/lib.rs `OPEN_WORLD_SECTOR_EDGE`,
     `OPEN_WORLD_ACTIVE_RADIUS`. Take credits: crates/nova_gameplay/src/
     inventory.rs `plan_credit_take`. Dock admission by combat state:
     crates/nova_ship/src/sections/docking_section/admission.rs. Role
     outlines, weapon slots and styles in the generated-ship-roles widget:
     web/src/widgets.ts `GENERATED_SHIP_ROLES`. -->

In **New Game**, ships are procedurally generated for each **civilization** and **role**.

<div class="widget" data-widget="generated-ship-roles">
<p>Four ship roles: Civilian (unarmed), Industrial (unarmed with cargo intake and optional mining beams), Scavenger (light armed ship), and Armored (heavily armed ship). Living civilizations field intact ships; extinct civilizations leave derelict wrecks.</p>
</div>

### Colors, shapes, and wrecks

Each civilization has its own **color palette** (shared across its ships, wrecks, and stations; neighboring civilizations never share a palette) and hull shape style. Color indicates faction, while the [HUD](../hud/) team indicator shows whether a ship is Ally, Neutral, or Enemy.

Active civilizations field intact AI ships that patrol near their spawn point (chasing up to ~5 km from their loop). Extinct civilizations leave **derelict wrecks** with only hull and docking ports intact; dock with a derelict to loot it or [strip](../interface/inventory/#stripping-a-wreck) its sections for parts.

Each ship starts with role-appropriate cargo and credits scaled by civilization advancement (wrecks hold roughly half the cargo and 10–25% of the credits of an intact ship). Dock with a derelict or neutralized ship and use **Take** or **Take credits** in [Inventory](../interface/inventory/#take-and-give); calm Ally and Neutral ships trade instead, while Enemy ships refuse docking.

### Station workers

Active stations operate **miner**, **trader**, and **patrol** worker ships while their sectors are loaded:

- **Miners:** Fly to nearby asteroids (or the ore type you choose in the [Ships](../interface/ships/) pane), mine ore into cargo, and unload at their station. Miners do not fight.
- **Traders:** Load surplus station stock, sell to another trading station of the same civilization within 100 km, and return credits to their home station. Traders do not fight.
- **Patrols:** Patrol around their station in 1-hour shifts and defend against enemies.

Sectors stream in 32 km cubes (5×5×5 active window). Unloaded sectors preserve ship destruction, looting, neutralization, and RCS state until you return.

## Encounters

<!-- Director, travel rule, placement and end rules:
     crates/nova_world_base/src/encounters.rs (`travel_counts`,
     TRAVEL_SPEED_MIN 50 m/s, STATION_STANDOFF 10 km, PLACE_LEAD_SECONDS 30,
     PLACE_LEAD 6 km to 40 km, PLACE_ASIDE 2 km, AMBUSH_BREAK_OFF 30 km,
     DERELICT_FOUND 1 km, `end_encounters`, `mark_encounter_bodies`). Gap,
     draw and offer window: crates/nova_gameplay/src/encounter.rs
     (ENCOUNTER_GAP_S 300 to 900 s, `plan_encounter_draw`,
     HAIL_OFFER_SECONDS 300). Base set:
     crates/nova_authoring/src/base_content/encounters.rs. Raider count and
     size: crates/nova_gameplay/src/jobs.rs `escort_raider_counts`,
     `escort_raider_size`. -->

During long flights in **New Game**, an **encounter** spawns ahead of your ship every 5 to 15 minutes of travel (while flying undocked above 50 m/s, more than 10 km from any station, out of combat, and without an active SOS call or encounter). Encounters spawn 6–40 km ahead along your flight path and 2 km to one side.

| Encounter | Description | Ends when |
|---|---|---|
| Distress call | Stranded civilian ship calls you and asks you to dock with it | You dock after accepting, decline, or 5 minutes pass |
| Supply call | Stranded civilian ship calls you and asks for specific items | You deliver and dock, decline, or 5 minutes pass |
| Ambush | Enemy raiders appear ahead (skipped for unarmed ships) | All raiders are destroyed/neutralized, or you move >30 km away |
| Derelict find | Civilian wreck marked with a gold `SIGNAL` chip | You fly within 1 km |

Distress calls and supply calls appear in [Comms](../hud/#comms-and-objectives), as a `DISTRESS CALL: <NAME>` HUD notice, as a gold `DISTRESS CALL` marker, and under **Available** in [Jobs](../interface/jobs/) (accept or decline in space, paid immediately on docking). Open World saves preserve encounter timers and active encounters.

## Ship section reference

See [Ship sections](../sections/) for the full catalog and links to every section kind.
