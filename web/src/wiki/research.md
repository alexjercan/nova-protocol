# Research

Research unlocks crafting recipes and provides gameplay bonuses. You manage research in the [Research pane](../interface/research/). You have one research queue. Your completed research applies to every station you own. Your research queue uses research packs from any ship or station that you own. You can research in flight or while docked, even before you own a station. Each civilization station starts with its own completed research, which you cannot change.

Some start roles begin a New Game with completed research: Industrial starts with **Mining Beam**, Bounty Hunter starts with **Point Defence**, and Scavenger starts with **Salvage Recovery I**. The other start roles begin with no completed research. A start role does not grant the prerequisites of its starting research, so you must research those separately if you need them.

## Research unlocks for Production, Rebuild, and Refit

When you complete research that unlocks an item or assembly recipe, that recipe becomes available. Recipes without a research requirement are available from the start. In the **Hull** pane, your completed research unlocks assembly recipes for **Refit**. At a station you own, **Production** and **Rebuild** use both your completed research and the station's own research.

## Research packs

<!-- Items: assets/base/items/base.nova; recipes:
     assets/base/recipes/base.nova; pack tiers:
     assets/base/research/base.nova. -->

Research costs research packs. Craft research packs and keep them on any ship or station that you own. Station markets buy research packs at recipe-based prices, but stations do not sell research packs and jobs do not request them. A station that you own can also craft research packs in its [Production](../interface/production/) slots.

<ul class="pack-cards">
<li>
<div class="pack-card__head"><svg class="game-icon is-research-pack" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#research"/></svg><a href="../items/#research-pack">Research pack</a><span>Research needed: <b>None</b></span></div>
<div class="pack-card__recipe">
<ul>
<li><svg class="game-icon is-material" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#material"/></svg><span>1 iron plate</span></li>
<li><svg class="game-icon is-material" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#material"/></svg><span>1 ceramic</span></li>
<li><svg class="game-icon is-material" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#material"/></svg><span>1 silicon</span></li>
</ul>
<span class="pack-card__time"><span>12 s</span></span>
<span class="pack-card__out"><svg class="game-icon is-research-pack" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#research"/></svg><span>1 research pack</span></span>
</div>
</li>
<li>
<div class="pack-card__head"><svg class="game-icon is-advanced-research-pack" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#research"/></svg><a href="../items/#advanced-research-pack">Advanced research pack</a><span>Research needed: <a href="../research-nodes/#t2-metallurgy">Advanced metallurgy</a></span></div>
<div class="pack-card__recipe">
<ul>
<li><svg class="game-icon is-material" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#material"/></svg><span>1 steel</span></li>
<li><svg class="game-icon is-parts" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#parts"/></svg><span>1 circuit</span></li>
<li><svg class="game-icon is-parts" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#parts"/></svg><span>1 panel</span></li>
</ul>
<span class="pack-card__time"><span>20 s</span></span>
<span class="pack-card__out"><svg class="game-icon is-advanced-research-pack" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#research"/></svg><span>1 advanced research pack</span></span>
</div>
</li>
<li>
<div class="pack-card__head"><svg class="game-icon is-expert-research-pack" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#research"/></svg><a href="../items/#expert-research-pack">Expert research pack</a><span>Research needed: <a href="../research-nodes/#t3-composites">Expert composites</a></span></div>
<div class="pack-card__recipe">
<ul>
<li><svg class="game-icon is-parts" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#parts"/></svg><span>1 composite</span></li>
<li><svg class="game-icon is-parts" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#parts"/></svg><span>1 circuit</span></li>
<li><svg class="game-icon is-parts" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#parts"/></svg><span>1 capacitor</span></li>
</ul>
<span class="pack-card__time"><span>30 s</span></span>
<span class="pack-card__out"><svg class="game-icon is-expert-research-pack" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#research"/></svg><span>1 expert research pack</span></span>
</div>
</li>
</ul>

Select research in the Research pane to see which packs it uses.

## The research queue

<!-- crates/nova_world_base/src/player_research.rs:
     `settle_player_research`, `ResearchCommand`;
     crates/nova_gameplay/src/research.rs `PlayerResearch::settle`,
     `research_unit_fits`, `research_queue_adds`, `research_queue_cancel`,
     `research_queue_move`. -->

You have one research queue with no size limit. It does not use a Production slot. The first research in the queue runs, and the others wait for their turn.

<div class="queue-strip">
<p>Queue</p>
<ol>
<li><span>Steel</span><b class="is-running">Running</b></li>
<li><span>Electronics</span><b class="is-queued">Queued 2</b></li>
<li><span>Advanced metallurgy</span><b class="is-queued">Queued 3</b></li>
</ol>
</div>

### Add research

Select research and press **Research** to add it to the end of the queue. If the research is `Locked`, the game adds its missing prerequisites in front of it.

### Change the order

Select queued research and use these buttons:

<dl class="queue-buttons">
<div><dt><span>First</span></dt><dd>Moves the research to the front of the queue.</dd></div>
<div><dt><span>Up</span></dt><dd>Moves the research one place forward.</dd></div>
<div><dt><span>Down</span></dt><dd>Moves the research one place back.</dd></div>
<div><dt><span class="is-cancel">Cancel</span></dt><dd>Removes the research from the queue.</dd></div>
</dl>

You cannot move research ahead of its prerequisites. When you change the order, the game moves related research too:

- **First** also moves the queued prerequisites to the front and places them before the research.
- **Up** also moves a prerequisite that is directly in front of the research.
- **Down** also moves research directly behind it that depends on it.
- **Cancel** also removes all queued research that depends on it.

### How packs are used

- Research uses packs one at a time. Each pack takes a set time, and the game removes the pack when that time ends. Used packs are not refunded.
- If research needs two or three types of pack, the game uses one pack of each type at the same time. If you run out of one type, the other types continue.
- Research uses packs from the ship or station you control first. After that it uses packs from your other ships and from the cargo and **Storage** of the stations you own.
- Packs on hired escorts and on the workers of your stations do not count.
- Stations that you own supply packs at any distance. If you are far away, the packs that a station makes in Production become available about once a minute.
- If you own none of the packs that are still needed, the queue waits. It continues when you get more packs.
- Cancelled or moved research keeps the packs that it has already used. If the running research is cancelled or loses its first place, you lose only the time already spent on the current packs.
- Research pauses when the game is paused. It also pauses while the Tab interface is open if **World in Tab** is set to **Stops**.
- If you [Switch](../interface/ships/) to another ship or station, the queue keeps its order and progress.

### When research is complete

The unlock applies immediately at every station you own, and the [HUD](../hud/#flight-readouts) displays a notice such as `RESEARCHED STEEL`. The next research in the queue then starts.

<a id="repeating-nodes"></a>
## Infinite research

<!-- crates/nova_gameplay/src/research.rs: `ResearchNodeDesign::costs_at`, `PlayerResearch::levels`, `level`,
     `researchable`, `settle`. -->

Research with **III+** in its name has no final level. You can research it again and again, one level at a time.

- After a level completes, the research shows `Ready` again. Select **Research** to queue the next level.
- Completed levels continue to apply while the next level is in progress.
- The research details show your current **Level** once you complete level 1.
- Level 1 is enough for other research that needs it as a prerequisite.
- Open World saves keep your completed research levels.

<!-- wiki-data:repeat -->
<!-- Generated by web/generate-wiki-data.mjs -->

Each level after level 1 adds 50% of the level 1 cost for each pack type. The game rounds each pack quantity up and keeps the same time per pack. For example, research that costs 30 packs at level 1 costs 30, 45, 60 packs across the first three levels.
<!-- /wiki-data:repeat -->

## Bonuses

<!-- Readers: crates/nova_gameplay/src/crafting.rs `CraftSpeed` (CraftTime,
     AmmoTime); crates/nova_gameplay/src/research.rs `PlayerResearch::unit_secs`
     (ResearchTime);
     crates/nova_scenario/src/objects/station.rs `queue_station_storage` and
     crates/nova_world_base/src/station_ledger.rs `StationBooks::settle` (StorageCap);
     crates/nova_ship/src/sections/railgun_section/firing.rs (RailRecoil) and
     crates/nova_ship/src/sections/ammo.rs `tick_section_reload`
     (RailReload). Floors: research.rs
     `ResearchStatType::floor_percent`; math: `GameResearchTree::scale`. -->

<ul class="bonus-cards">
<li>
<p class="bonus-card__name"><svg class="game-icon is-bonus" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#bonus"/></svg>Crafting time</p>
<p>Batch crafting time on ships and stations, Hull prerequisite crafting, and Production at owned stations.</p>
<dl>
<div><dt>Craft Speed I, II</dt><dd>-10% each</dd></div>
<div><dt>Craft Speed III+</dt><dd>10% of the remaining difference per level</dd></div>
<div class="is-limit"><dt>Limit</dt><dd>40% of base time</dd></div>
</dl>
</li>
<li>
<p class="bonus-card__name"><svg class="game-icon is-bonus" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#bonus"/></svg>Ammo crafting time</p>
<p>Extra time multiplier for recipes that produce ammunition. Does not change weapon reload or ammo use.</p>
<dl>
<div><dt>Ammo Craft Speed I, II</dt><dd>-20% each</dd></div>
<div><dt>Ammo Craft Speed III+</dt><dd>5% of the remaining difference per level</dd></div>
<div class="is-limit"><dt>Limit</dt><dd>40% of base time</dd></div>
</dl>
</li>
<li>
<p class="bonus-card__name"><svg class="game-icon is-bonus" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#bonus"/></svg>Research time</p>
<p>Time that your research takes to use one pack. A station's own research does not affect it.</p>
<dl>
<div><dt>Research Speed I, II</dt><dd>-10% each</dd></div>
<div><dt>Research Speed III+</dt><dd>5% of the remaining difference per level</dd></div>
<div class="is-limit"><dt>Limit</dt><dd>50% of base time</dd></div>
</dl>
</li>
<li>
<p class="bonus-card__name"><svg class="game-icon is-bonus" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#bonus"/></svg>Storage capacity</p>
<p>The separate <strong>Storage</strong> compartment at every station you own. Does not change cargo capacity.</p>
<dl>
<div><dt>Storage I, II</dt><dd>+25% each</dd></div>
<div><dt>Storage III+</dt><dd>+5% per level</dd></div>
<div class="is-limit"><dt>Limit</dt><dd>None</dd></div>
</dl>
</li>
<li>
<p class="bonus-card__name"><svg class="game-icon is-bonus" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#bonus"/></svg>Rail recoil</p>
<p>Railgun recoil on the ship you currently control.</p>
<dl>
<div><dt>Rail focus</dt><dd>-25%</dd></div>
<div class="is-limit"><dt>Limit</dt><dd>75% of base recoil</dd></div>
</dl>
</li>
<li>
<p class="bonus-card__name"><svg class="game-icon is-bonus" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#bonus"/></svg>Rail reload</p>
<p>Railgun reload time on the ship you currently control.</p>
<dl>
<div><dt>Rail battery</dt><dd>-15%</dd></div>
<div class="is-limit"><dt>Limit</dt><dd>85% of base time</dd></div>
</dl>
</li>
</ul>

Craft uses your research. Production at an owned station uses both your research and the station's research, counting any shared research once. Ammunition recipes use both the crafting time multiplier and the ammo crafting time multiplier. For example, Craft Speed I and Ammo Craft Speed I multiply to 0.90 x 0.80 = 0.72 of the base time. The minimum limit applies to each multiplier before they multiply together.

Fixed I and II bonuses for the same stat add together. Each **III+** level then reduces the remaining difference between the current scale and its minimum limit by the listed percentage. For example, Craft Speed I and II bring the time scale to 80%, leaving a 40-point difference above the 40% limit. Level 1 of Craft Speed III+ removes 10% of those 40 points (4 points), bringing the time scale to 76%.

Rail recoil and rail reload bonuses apply only to the ship you currently control. Your other ships and NPC ships do not receive them. If you switch away during a reload, the reload keeps its progress and continues at the base rate. If you switch to a ship that is reloading, your bonus applies to the remaining reload time.

**Storage cap** in the Research pane shows only your research bonus. A civilization station uses only its own research for Storage capacity. An owned station uses both your research and its own research, counting any shared research once at your level. This bonus increases station **Storage** capacity and does not change ship or station cargo capacity.

The Research pane shows each time bonus and railgun bonus as a percentage, such as `-24 %`. The Stations pane shows the two crafting time bonuses used in Production.

### Salvage Recovery

<!-- crates/nova_gameplay/src/research.rs
     `ResearchEffectType::SalvageRecovery`,
     `GameResearchTree::salvage_recovery`; paid by
     crates/nova_gameplay/src/inventory.rs `StripRecovery`. -->

When you [strip a whole wreck](../interface/inventory/#stripping-a-wreck), some parts are lost. **Salvage Recovery I**, **II**, and **III+** recover a share of those lost parts: 10% for I, 10% for II, and 5% per level for III+, each applied to the parts still lost after earlier levels. With I and II, Strip recovers 19% of the lost parts. This bonus applies only to whole-wreck **Strip**; **Remove** at a station and dropped canisters use their normal yields. Strip totals the losses of all stripped sections by part type and rounds down once per part type.

<a id="the-base-tree"></a>
## Research tree

The research tree has three groups in the base game. Each group has a heading, and its number depends on the research packs that the research costs:

- **Complexity 0** is Core engineering, which you have from the start.
- **Complexity 3** is all research that costs only the basic **Research pack**.
- **Complexity 4** is all research that costs **Advanced research packs** or **Expert research packs**.

In each group, research with more prerequisites is further to the right. See the [research tree](../research-nodes/) for the cost, prerequisites, and effects of each research.
