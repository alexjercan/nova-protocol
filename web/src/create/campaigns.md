# Campaign files

A campaign groups scenarios under one heading in the Scenarios menu and sets their display and replay order. Each member ID refers to a separate [`scenario`](../scenarios/) declaration, where the mission logic lives.

<a id="file-shape"></a>
## Campaign content and bundle files

A campaign can have its own content file:

```ron
[
    Campaign((
        id: "freight_wars",
        name: "Freight Wars",
        scenarios: [
            "freight_wars/arrival",
            "freight_wars/ambush",
            "freight_wars/escape",
        ],
    )),
]
```

List that file in the mod's bundle manifest:

```ron
content: [
    "campaign.content.ron",
    "arrival.nova",
    "ambush.nova",
    "escape.nova",
],
```

See [Mod files](../mod-files/) for the complete folder and bundle shape.

<a id="fields"></a>
## Campaign fields

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | Stable campaign key. Prefix it with your mod id to avoid collisions. |
| `name` | string | required | Campaign heading shown in the Scenarios menu. |
| `scenarios` | list of scenario ids | required | Members in display and replay order. Every id must resolve after all enabled mods merge. |

A missing member id is a lint error. A duplicate member is a warning because it would show the same chapter more than once.

## How campaign order works

The member list sets menu grouping and replay order. Add a [`NextScenario`](../actions/#nextscenario) action to a scenario when play should continue directly into the next chapter.

Players can replay any campaign chapter directly from its row in the Scenarios menu. Each member must be a launchable chapter: naming a [`role: Backdrop` or `role: Lesson`](../scenarios/#roles) scenario, or a scenario that requires a session seed, is a lint error.

```nova
next_scenario(scenario_id = "freight_wars/ambush", linger = true)
```

<a id="adding-or-replacing-a-campaign"></a>
## Add or replace a campaign

- A new campaign id adds a campaign alongside existing campaigns.
- Reusing an existing campaign id replaces its full name and member list.
- Replacing a campaign does not replace its member scenarios; overlay those scenario ids separately if needed.

The base scenario ids, and where the shipped story campaign lives, are listed in the [base content catalog](../base-content/#scenario-ids).

<a id="check-it"></a>
## Check the campaign with lint

From the repository root:

```sh
nix develop --command cargo run content lint --target path/to/your-mod
```

Then enable the mod and open the Scenarios menu to confirm the campaign heading, chapter names, order, and transitions.
