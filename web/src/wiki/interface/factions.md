# Factions

The **Factions** tab lists the factions you have met in Open World and your relation with each one. You can also pay for a **Ceasefire** here.

<figure class="figure">
    <!-- Capture: assets/wiki-interface-factions.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-interface-factions.png</span>
        <span class="figure__placeholder-note">The Factions tab with Ally, Neutral, and Enemy factions, and a faction with its Neighbours in the details</span>
    </div>
</figure>

<a id="factions"></a>
## Faction list

<!-- Pane: crates/nova_interface/src/factions/mod.rs (`FACTION_COLUMNS`); rows:
     factions/view.rs; met: crates/nova_world_base/src/chart.rs `meet` and
     crates/nova_gameplay/src/civilization.rs `CivilizationRelations::met`. -->

A faction appears in the list when you find one of its stations or when your relation with it changes. It then stays in the list.

| Column | What it shows |
| --- | --- |
| **Name** | The name of the faction. |
| **Relation** | `Ally`, `Neutral`, or `Enemy`. |
| **Clears** | The time until an Enemy relation ends by itself. |
| **Adv** | How advanced the faction is, in percent. A higher number makes a Ceasefire more expensive. |
| **Ceasefire** | The price of a Ceasefire, for Enemy factions only. |

Use the **Relation** buttons (**All**, **Ally**, **Neutral**, **Enemy**) to show only some factions. Select the **Name**, **Relation**, or **Adv** column header to sort the list.

## What each relation means

<!-- Docking: crates/nova_ship docking admission; buying:
     crates/nova_interface/src/deals/station_buy.rs `station_gate`. -->

| Relation | Effect |
| --- | --- |
| `Ally` | You can dock, trade, accept jobs, hire ships, and buy stations. |
| `Neutral` | You can dock, trade, and accept jobs. |
| `Enemy` | Stations refuse docking, and the faction's ships and stations attack you. |

## How relations change

<!-- crates/nova_gameplay/src/civilization.rs: OFFENCE_STEP 3,
     OFFENCE_WINDOW_SECONDS 3600, MERIT_STEP 3, PROVOKED_WINDOW_SECONDS 900,
     ENEMY_DECAY_SECONDS 7200; crates/nova_world_base/src/relation.rs
     `record_offence`, `record_provocation`, `apply_offence`. -->

Relations have three steps: `Enemy`, `Neutral`, and `Ally`. All times are in game time.

| What you do | What happens |
| --- | --- |
| Hand in 3 jobs at the faction's stations | The relation improves by one step. |
| Neutralize 3 of the faction's ships or stations within 1 hour | The relation gets worse by one step. Kills by your fleet also count. |
| Damage one of its Neutral or Ally ships or stations until it fires back | The faction becomes `Enemy` for 15 minutes. |

### The Clears column

| Value | Meaning |
| --- | --- |
| `-` | The faction is not your Enemy. |
| A time, with no Ceasefire price | You provoked the faction. The earlier relation returns when the time ends. |
| A time, with a Ceasefire price | Your attacks made the faction an Enemy. The relation returns to `Neutral` after 2 hours. The time starts again if you neutralize another of its ships or stations. |
| `Never` | The faction was your Enemy from the start. Time does not change this relation. |

## Neighbours

<!-- factions/detail.rs `spawn_neighbours`; crates/nova_world_base/src/relation.rs
     `apply_offence`. -->

Select a faction to see its **Neighbours**: the factions near it and their relation with the selected faction. This table does not show their relation with you. Relations between factions never change.

Neighbours react when your attacks make your relation with a faction one step worse:

- Your relation with each `Ally` of that faction also gets one step worse.
- Your relation with each `Enemy` of that faction improves by one step.

Handing in jobs and paying for a Ceasefire change only your relation with that one faction. Ships of two factions that are enemies attack each other on sight.

## Pay for a Ceasefire

<!-- factions/ceasefire.rs; price: crates/nova_world_base/src/relation.rs
     `CEASEFIRE_CR`. -->

A **Ceasefire** changes an Enemy relation to `Neutral` at once.

1. Select an Enemy faction that has a price in the **Ceasefire** column.
2. Press **Ceasefire** in the details. The credits leave your ship immediately, and the game does not ask you to confirm.

<figure class="figure">
    <!-- Capture: assets/wiki-interface-factions-ceasefire.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-interface-factions-ceasefire.png</span>
        <span class="figure__placeholder-note">An Enemy faction in the details with its Ceasefire price and button</span>
    </div>
</figure>

The price is between 1,000 and 10,000 credits. More advanced factions ask for more. You can pay from anywhere, docked or in flight. If you do not have enough credits, the price is red and the button is disabled.

A Ceasefire also clears your earlier attacks on that faction. A faction that you only provoked has no Ceasefire price, because its relation returns by itself.

Open World saves keep your relations and their timers. See [Factions](../../factions/) for how ships choose targets.
