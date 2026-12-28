# Research

The **Research** tab shows your research tree and your research queue. You can use it from anywhere, even before you own a station. See [Research](../../research/) for the bonuses, the research packs, and how the queue works.

<figure class="figure">
    <!-- Capture: assets/wiki-interface-research.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-interface-research.png</span>
        <span class="figure__placeholder-note">The Research tab with the research tree, the Queue bar, and selected research in the details</span>
    </div>
</figure>

<a id="research"></a>
## The research tree

<!-- Pane: crates/nova_interface/src/research/mod.rs (`band_word`,
     `PAN_THRESHOLD`); columns and links: research/tree.rs; states:
     research/view.rs (`NodeStateType`, `node_state`). -->

Read the tree from left to right. Research is grouped under headings such as `Complexity 3`, and research with more prerequisites is further to the right. A line connects each prerequisite to the research that needs it.

| To do this | Use |
| --- | --- |
| Scroll up and down | Mouse wheel |
| Scroll left and right | <kbd>Shift</kbd> and mouse wheel, or the scroll bar under the tree |
| Move in any direction | Drag the tree |
| See the details of research | Click it |
| Clear the selection | Click the selected research again |
| Start research | Double-click it |

### Research states

| State | Meaning |
| --- | --- |
| `Ready` | You have all prerequisites and can start this research. |
| `Locked` | At least one prerequisite is not complete. |
| `Running` | This research is first in the queue and is using research packs. |
| `Blocked` | This research is first in the queue, but you own none of the packs it still needs. |
| `Queued 2` | This research waits in the queue. The number is its position. |
| `Done` | This research is complete. |

[Infinite research](../../research/#repeating-nodes) shows `Ready` again after each level. Research that has used some of its packs shows a progress bar.

## Start research

<!-- research/detail.rs `spawn_research`, `node_verb`; double click:
     research/mod.rs `ResearchChipType`; prerequisites:
     crates/nova_gameplay/src/research.rs `research_queue_adds`. -->

Select research and press **Research**, or double-click it in the tree. The game adds it to the end of the queue. If the research is `Locked`, the game adds its missing prerequisites first.

Research uses the packs in the cargo of your ships and in the cargo and **Storage** of the stations you own. Packs on hired escorts and on station workers do not count. See [How packs are used](../../research/#how-packs-are-used).

## Research details

<!-- research/detail.rs `spawn_node`; effects: research/view.rs `effect`. -->

With research selected, the details show:

- **Level**, for infinite research that has at least one complete level.
- The research packs that are still needed, compared with the packs on all your ships and stations. The figures are red if you do not have enough. `Done` research shows the packs that it used.
- The work time that is left. Hover over it to see the base time and the effect of your **Research time** bonus. The work time does not include time spent waiting for missing packs.
- The progress in percent.
- **Effects**: the recipes, sections, and bonuses that you get. Hover over an effect to see more about it.

## The Queue bar

<!-- research/mod.rs `ResearchQueueOverlay`, `ResearchChipType::Queue`;
     work time: research/view.rs `queue_time_tip`. -->

The **Queue** bar appears at the bottom of the tree when the queue has research in it. It shows the research in order, with the running research first, and the total **Work time**. Click research in the bar to see its details, or double-click it to cancel it.

### Change the queue

<!-- crates/nova_gameplay/src/research.rs `research_queue_move`,
     `research_queue_cancel`. -->

Select queued research to see these buttons in the details:

| Button | What it does |
| --- | --- |
| **First** | Moves the research to the front of the queue. |
| **Up** | Moves the research one place forward. |
| **Down** | Moves the research one place back. |
| **Cancel** | Removes the research from the queue. |

Prerequisites always stay in front of the research that needs them. The game moves or cancels related research when this is necessary, and a button is disabled when the research cannot move that way. See [Change the order](../../research/#change-the-order) for the full rules.

Cancelled research keeps the packs that it has already used. If the running research loses its first place, you lose only the time already spent on the current packs.

## Your bonuses and packs

<!-- research/detail.rs `spawn_player`, `packs_warning`; research/view.rs
     `stat_word`, `percent_text`. -->

With no research selected, the details show two lists.

<figure class="figure">
    <!-- Capture: assets/wiki-interface-research-bonuses.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-interface-research-bonuses.png</span>
        <span class="figure__placeholder-note">The Research tab with no research selected, showing the Bonuses and Packs lists</span>
    </div>
</figure>

**Bonuses** shows the total effect of your completed research:

| Bonus | What it changes |
| --- | --- |
| **Crafting time** | The time to craft items. |
| **Ammo crafting time** | An extra change to the time to craft ammunition. |
| **Research time** | The time to use one research pack. |
| **Storage cap** | The size of **Storage** at the stations you own. |
| **Rail recoil** | The recoil of railguns on the ship you control. |
| **Rail reload** | The reload time of railguns on the ship you control. |

A negative percentage for a time or for recoil means a shorter time or less recoil. A positive percentage for **Storage cap** means more room. See [Bonuses](../../research/#bonuses) for the limits.

**Packs** shows the research packs that the whole queue still needs, compared with the packs on all your ships and stations.

## When research runs

Research continues while you fly and while the Tab interface is open. If **World in Tab** is set to **Stops** in **Settings**, research pauses while the interface is open. If you switch to another ship or station, the queue continues. Open World saves keep your completed research, your queue, and its progress.
