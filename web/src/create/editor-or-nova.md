# Editor or .nova?

<!-- Editor facts: ./mod-editor.md and its sources. Lint command:
     ./publish-a-mod.md. -->

You can create a mod in the in-game **Mod Editor**, write its source as `.nova`
text files, or use both workflows in the same mod. The game loads mods from both
workflows in the same way.

## The Mod Editor

The Mod Editor runs inside the game so you can see ships and scenarios while you
edit them.

- Place ships and objects with the mouse.
- Build scenario scripts from blocks in **Events**.
- Check errors while you work in the **Problems** tab.
- Select **Play** to test your scenario in the game.

Follow [Create](../#1-open-the-mod-hub) for the walkthrough steps, or see
[The Mod Editor](../mod-editor/) for every panel and shortcut.

## .nova files

You can write `.nova` files in any text editor, and an AI agent can edit them as
well.

- Edit multiple declarations at once with search and replace.
- Keep comments and review changes in version control.
- Use [The .nova language](../nova-language/) as a single syntax reference for
  yourself or an AI agent.
- Run `content lint` in a terminal to check for errors.

See [The .nova language](../nova-language/) for the syntax, or follow
[Create your first scenario](../author-a-scenario/) to edit a working example
mod.

## Mod Editor and .nova workflows

| Task | Mod Editor | Mod files |
|---|---|---|
| Move a ship 200 m | Drag the move handle or enter a position in the Inspector. | Change `position` in its `spawn_scenario_object` call. |
| Add a victory condition | Add an event, filter, and Outcome block in Events. | Write an `on OnEnter` handler with a filter and an `outcome` action. |
| Add an item, recipe, or research node | Select **Add > Asset** and edit it in the Form view. | Write an `item`, `recipe`, or `research` block. |
| Add a ship section | Use the Section view for the mesh, collider, and sockets. | Write a `section` block and a `section_presentation` block. |
| Add a station | Mark a ship as a station in a scenario. | Write a `station` block and a `station_presentation` block. |
| Add a lesson | Use the mod files for this task. | Write a `lesson` block in a `.content.nova` file. |
| Edit multiple declarations | Edit each declaration in its form. | Use search and replace in a text editor. |

## Using both workflows

You can combine both workflows. Select **Import** in the Mod Hub to open a mod
written by hand. **Import** is available only in the desktop version of the
game.

If you edit and save a file in the Mod Editor, the editor rewrites that file and
removes its comments and custom formatting. Files that you do not edit in the
editor stay unchanged.
