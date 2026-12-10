# Create

Nova Protocol supports data-driven mods. A mod can add campaigns, playable
scenarios, ship sections, whole ships and skin styles, menu backdrops, story
messages, objectives, enemies, and custom art or audio. The shipped story
campaign is itself a mod, and portal mods use the same content system available
to mod authors.

You need a text editor and a local copy of the repository. Start with one small
scenario, play it, then publish it when it works.

<div class="wiki-index__grid">
<a class="wiki-index__card" href="author-a-scenario/">
<div class="wiki-index__cardhead"><h3 class="wiki-index__cardtitle">Create mods</h3></div>
<p class="wiki-index__cardsum">Write scenarios, campaigns, ships, and styles as data files. No game code and no Rust build.</p>
</a>
<a class="wiki-index__card" href="../dev/">
<div class="wiki-index__cardhead"><h3 class="wiki-index__cardtitle">Develop Nova</h3></div>
<p class="wiki-index__cardsum">Work on the game itself in Rust, and add the events, actions, and section kinds mods then use.</p>
</a>
</div>

## Learn to mod

Follow this path in order:

1. **[Create your first scenario](author-a-scenario/)** - edit the
   working Example Mod, follow one objective from setup to victory, and launch
   it from the Scenarios menu. This introduces events, filters, actions, and
   variables without requiring the full reference.
2. **[The Mod Editor](mod-editor/)** - build the same content in the game, with
   its panels, keys, undo, and packaging.
3. **[Publish a mod](publish-a-mod/)** - turn finished content into a
   release, run the lint and loader checks, preview the portal, and make it
   installable by other players.
4. **[Open the modding reference](reference/)** - learn the complete
   format when you are ready to build larger maps, campaigns, custom ship parts,
   and more complex mission logic.

## What can a mod contain?

- **Campaigns** group scenarios into an ordered story.
- **Scenarios** create playable maps and script them with events, filters,
  actions, objects, and variables.
- **Ship sections** add or replace hulls, thrusters, controllers, turrets, and
  torpedo bays.
- **Ships and styles** author whole hulls once, spawn them by id, and restyle
  the cladding they wear.
- **Lessons** add screens to the in-game handbook.
- **Research nodes and packs** extend the station research tree: what a
  station builds and crafts, and what its research costs.
- **Resources** provide your own images, models, sounds, thumbnails, and
  skyboxes.

The [Mod files](mod-files/) page shows how those pieces fit into one
folder and bundle.

## Look it up

The [modding reference](reference/) is the exhaustive catalog:

- [Mod files](mod-files/) - folder, bundle, content files, resources,
  dependencies, and overlays.
- [Campaign files](campaigns/) - campaign fields and chapter order.
- [Scenario files](scenarios/) - scenario metadata and handler shape.
- [Ship sections for mods](sections/) - every section kind and field.
- [Ships for mods](ships/) - whole hulls authored once and spawned by id.
- [Stations for mods](stations/) - parked hulls with a docking port, what
  they hold and what a docked ship does there.
- [Start roles for mods](start-roles/) - New Game starts: a hull and a kit.
- [Price tables for mods](prices/) - the factors a generated trader prices by.
- [Research for mods](research/) - research nodes and packs, the merged-tree
  lint, the tree layout and saves.
- [Trade profiles for mods](trade-profiles/) - what a visiting ship trades and posts.
- [Ship skin styles for mods](styles/) - the look a hull's cladding wears.
- [Training lessons for mods](lessons/) - a handbook screen and the practice
  range it hands off to.
- [Base content catalog](base-content/) - reusable ids and
  `dep://base/` assets.

Scenario scripting then branches into [Events](events/),
[Filters](filters/), [Actions](actions/),
[Scenario objects](objects/), and
[Variables and expressions](expressions/).

## Extend the engine

The reference lists everything RON content can use. Adding a new event, filter,
action, object kind, or section kind requires a game-code change. Contributors
can start with the [developer book](../dev/).
