# Publish a mod

Use this guide after your mod works locally. It covers packaging, content lint, and generating the static mod portal files that players install.

If you still need the folder or manifest, start with [Mod files](../mod-files/). For content authoring, see [Create your first scenario](../author-a-scenario/), [Campaign files](../campaigns/), or [Ship sections for mods](../sections/).

<a id="package-from-the-editor"></a>
## Package a mod from the Mod Editor

For a mod built in the Mod Editor, you can skip the manual folder setup in section 1. Open **File > Package** to view the version, output folder, file name, lint check, and included files. Use the version bump buttons before packaging if needed. **Package** writes `<id>-<version>.zip` under `exports/` in the game's data directory and displays the path and size with **Copy Path** and **Open Folder**.

Packaging removes the `editor_` prefix from the mod ID and updates dependencies on other editor mods to match (for example, `editor_red-run` at version `0.1.0` writes `red-run-0.1.0.zip`).

The zip places the mod files at its root. To publish on the portal, extract it to `webmods/<id>/` and continue at section 2. To share it directly, players can install the zip with **Import** in the Mod Hub.

Validation errors block **Package** (the window shows the first errors, and **Problems** lists all of them). A missing dependency blocks **Package** while still allowing **Save**. **Import** rejects zips with absolute paths, paths outside the mod folder, or no manifest, and prompts for confirmation if the mod ID is already installed. **Package** and **Import** are desktop-only.

## 1. Prepare the release folder

Portal source mods live at `webmods/<id>/`. The folder name is the public mod ID and URL segment.

Create this layout:

```text
webmods/my-mod/
|- my-mod.bundle.ron
|- my-mod.nova
|- CHANGELOG.md
`- thumbnails/
   `- mission.png
```

Use only lowercase ASCII letters, digits, and `-` for the directory ID, and do not reuse a shipped mod ID.

Create `webmods/my-mod/my-mod.bundle.ron`:

```ron
(
    content: ["my-mod.nova"],
    resources: ["thumbnails/mission.png"],
    meta: (
        name: "My Mod",
        description: "One complete mission.",
        author: "Your Name",
        version: "1.0.0",
        dependencies: ["base"],
    ),
)
```

Create `webmods/my-mod/my-mod.nova` with your tested `scenario` declaration:

```nova
scenario my_mod/first_mission {
  name = "My First Mission"
  description = "One complete mission."
  cubemap = "dep://base/textures/cubemap.png"
  world = void(interface = [map, hull, inventory])
  // Use the handlers you already tested.
}
```

Copy any images, models, or sounds used by the scenario into this folder and list each path under `resources`. Declare your IDs in the `my_mod/` namespace (the mod ID with `-` replaced by `_`). Keep exactly one root `*.bundle.ron` file, and make sure every listed content file, resource, and dependency exists.

`base` is always available, so declaring it in `dependencies` is optional; portal mods list it for clarity.

## 2. Set the version

The game detects updates by comparing the installed version string with the catalog version string.

Use a clear release sequence such as `1.0.0`, `1.1.0`, and `1.1.1`, and change the version before every republish. The portal stores releases under `<id>/<version>/`, so reusing a version prevents players from receiving the update.

Maintain a mod-local `CHANGELOG.md` across releases:

```md
# Changelog

## 1.1.0

- Added a second mission.
- Rebalanced the escort ship.
```

## 3. Lint the mod

From the repository root:

```sh
nix develop --command cargo run content lint \
    --target webmods/my-mod \
    --report /tmp/my-mod-report.html
```

Open `/tmp/my-mod-report.html`, fix every error, and review every warning. The report checks references, duplicate IDs, asset membership, ship geometry, scenario flow, and other content rules.

To document an intentional balance warning, add its reason to the mod's [`balance_acks.ron`](../mod-files/#balance-acknowledgments). The linter reads that file from the bundle.

## 4. Generate the portal

Generate a local portal tree:

```sh
python3 scripts/gen-portal.py \
    --source webmods \
    --shipped assets/mods.catalog.ron \
    --out /tmp/nova-mod-portal
```

The script validates every portal mod, exits non-zero on publishing errors, and writes:

```text
/tmp/nova-mod-portal/
|- catalog.json
`- my-mod/
   `- 1.0.0/
      |- my-mod.bundle.ron
      |- my-mod.nova
      `- thumbnails/mission.png
```

Each file entry in `catalog.json` includes its byte size and SHA-256 hash, which the game verifies during download. Open `catalog.json` to confirm your ID, name, version, dependencies, and file list.

## 5. Publish

Commit the complete `webmods/my-mod/` folder to the published branch. Web deployment regenerates the portal catalog and copies the versioned files.

Players install the mod in-game:

1. Open **Mods**.
2. Browse the online catalog.
3. Install the mod.
4. Enable it.
5. Open **Scenarios** to play its visible scenarios.

The game verifies downloaded files before installation and loads installed mods through the same bundle loader as shipped mods.

## Publish an update

For each update:

1. Edit your content or resources.
2. Bump `meta.version`.
3. Add a changelog entry.
4. Run content lint and review the report.
5. Regenerate `/tmp/nova-mod-portal`.
6. Confirm the new version in `catalog.json`.
7. Publish the updated folder.

Changing dependencies is a content change—bump the version and note it in the changelog.

<a id="preview-the-repository-portal"></a>
## Preview the mod portal

The deployed portal is static: the site serves the game at `/play/`, the catalog at `/mods/catalog.json`, and versioned files under `/mods/<id>/<version>/`. Browsers require the game and portal to share one origin.

For a live local preview that regenerates the portal when `webmods/` changes:

```sh
nix develop --command scripts/serve-web.sh
```

Open the printed URL, launch the web game, open **Mods**, and select **Explore online**. The site, game, and portal run on separate local servers proxied onto one origin.

To preview the full static deployment layout:

```sh
nix develop --command scripts/preview-web.sh
```

This creates sibling `/play/` and `/mods/` directories; rerun it after making changes.

Native builds do not enforce browser CORS. To test the generated portal against a native build:

```sh
nix develop --command scripts/serve-mods.sh
# Use the printed port in a second shell:
NOVA_MODDING_PORTAL_URL=http://localhost:<port>/mods \
    nix develop --command cargo run
```

Always place the portal at the sibling path `/mods/` beside `/play/`, never under `/play/mods/`.

## What the portal verifies

`gen-portal.py` checks bundle metadata, file membership, IDs, dependencies, resource references, sizes, and hashes. It does not validate scenario or section logic, so every release needs both checks:

1. `content lint` for loading and content rules.
2. `gen-portal.py` for package and catalog rules.

Repository CI also runs loader integration tests. Test your scenario in the game to verify the player experience.

The generated catalog is deterministic and includes each mod's ID, version, manifest path, metadata, total size, and per-file sizes and SHA-256 hashes. The game verifies downloads before adding them to its local mod cache.

## Publishing failures

- **No mod found.** Set `--source` to the portal source directory.
- **Invalid id.** Rename the folder using lowercase ASCII letters, digits, and `-`.
- **Wrong bundle count.** Keep exactly one root `*.bundle.ron` file.
- **Missing member.** Add each missing file listed in `content` or `resources`, or remove its entry.
- **Unknown dependency.** Publish the dependency or use a shipped ID.
- **Shipped id collision.** Choose a new portal ID.
- **No visible scenario.** Include at least one launchable `role = chapter` scenario if you want players to launch it from the Scenarios menu.
