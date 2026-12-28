# Comms

The **Comms** tab keeps the objectives and the messages of your current game. Use it to read a message again or to check what to do next.

<figure class="figure">
    <!-- Capture: assets/wiki-interface-comms.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-interface-comms.png</span>
        <span class="figure__placeholder-note">The Comms tab in a story chapter, with the open objective on the left and the messages on the right</span>
    </div>
</figure>

<a id="comms"></a>
## Objectives

<!-- crates/nova_interface/src/comms/objectives.rs; source:
     crates/nova_gameplay/src/objectives.rs `GameObjectives`. -->

The panel on the left lists the objectives that the scenario gave you.

- **Objectives** shows the open objectives, each with a hollow diamond. The number beside the heading is the number of open objectives. If all of them are complete, the list shows `None open.`
- **Completed** shows the completed objectives, each with a filled diamond. The newest one is at the top.

The panel appears after the game gives you the first objective. Without objectives, the messages use the full width of the tab.

In Open World, accepted jobs and the goal of your start role are in the [Jobs](../jobs/) tab.

## Messages

<!-- crates/nova_interface/src/comms/mod.rs (`update_comms_view`, `DRAWN_MAX`);
     source: crates/nova_hud/src/comms_panel.rs `StoryFeed`. -->

The **Messages** list shows everything that characters said to you, with the oldest message at the top. The number beside the heading is the total number of messages.

Each message shows the speaker's picture, name, and words. A speaker without a picture shows the first letter of their name. If the same speaker says several messages in a row, only the first one shows the picture and the name.

The tab opens at the newest message. Scroll up with the mouse wheel to read older messages. New messages appear at the end of the list, and the list follows them unless you scrolled up.

The list shows the newest 200 messages when you open the tab. If there are more, a line at the top, such as `35 older messages`, shows how many are not listed.

Messages also appear in the [dialogue box](../../hud/#comms-and-objectives) while you play. Reading them in the Comms tab does not change the dialogue box.

## Saved messages and objectives

<!-- crates/nova_scenario/src/resume.rs `story`, `objectives`,
     `completed_objectives`. -->

Each new game or scenario starts with empty lists. Open World saves keep the messages and the objectives.
