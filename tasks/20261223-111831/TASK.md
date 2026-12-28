# Upload a --features steam build to Steam from CI

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: backlog,moveto

## User facts
- Add a CI job that builds the game with `--features steam` and uploads it to Steam.
- Do not start until the Steamworks app, depots and build account are set up.

## Context
- The `steam` feature exists: root `steam` -> `nova_core/steam` -> `nova_menu/steam` -> `nova_achievements/steam` (`steamworks` 0.13.1). See [achievements task](../20261220-193356/TASK.md).
- `steamworks-sys` bundles Valve's redistributables and its `build.rs` copies the platform library into its `OUT_DIR` (`target/<profile>/build/steamworks-sys-*/out/`). The binary links it dynamically and must find it at run time.
- `.github/workflows/release.yaml` builds the itch and GitHub release artifacts without Steam. Those stay Steam-free.

## Scope
- A separate Steam job, not a change to the existing release artifacts.
- Linux: ship `libsteam_api.so` beside the binary; link with rpath `$ORIGIN` only for the Steam build (Steam does not put the game folder on `LD_LIBRARY_PATH`).
- Windows: ship `steam_api64.dll` beside the `.exe`.
- macOS: ship `libsteam_api.dylib` in `Contents/MacOS/`; rpath `@executable_path`.
- Upload with `steamcmd` / SteamPipe (app build VDF, depot VDFs) using a dedicated build account in GitHub secrets.
- Never ship `steam_appid.txt`; Steam supplies the app id at launch.

## Done when
- A tagged release produces a Steam build on a non-default branch for each platform.
- The Linux build starts under the Steam client with no `LD_LIBRARY_PATH` change, and `ldd` resolves `libsteam_api.so` from the game folder.
- An achievement earned in that build appears on the Steam profile.
