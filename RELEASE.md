# Release checklist

Release the game from `master`. Use semantic versions and tags in the form
`vX.Y.Z`. Comic publication uses separate `comic-*` tags and does not bump the
game version. See the [comic publishing procedure](web/src/comics/README.md#publishing-the-comic).

## Prepare

- [ ] Confirm the intended work is complete and `master` is green.
- [ ] Review everything since the previous tag. Ensure user-visible changes are in `CHANGELOG.md` and affected wiki pages are current.
- [ ] Confirm the developer book is current: `docs/` is the mdbook source, so pages the cycle's changes touched must already be updated (`nix develop --command mdbook build` is green).
- [ ] Check the game, web build, and release-critical player paths.

## Set the version

- [ ] Choose the next version from the scope of the changes.
- [ ] Update `workspace.package.version` in `Cargo.toml`.
- [ ] Refresh `Cargo.lock` and confirm the Nova packages use the new version.
- [ ] Do not change `WORLD_SAVE_VERSION` for the release: it is the save schema tag (`v1`), not a game version. A breaking save layout change bumps it on `master` when it lands; an addition whose absence has a defined meaning keeps it.

## Finish the release notes

- [ ] Replace the current `Unreleased` changelog section with `[X.Y.Z] - YYYY-MM-DD`.
- [ ] Add a new, empty `Unreleased` section at the top.
- [ ] Merge duplicate subsystem headings and check every entry against the changes since the previous tag.
- [ ] Update the changelog comparison links: point `unreleased` at the new tag and add the new version range.
- [ ] Update News: add a post for a feature release, or add a point-release section to the parent feature post for a patch release.

## Publish

- [ ] Commit the version, changelog, News, and any final documentation updates.
- [ ] Check the final commit and create the `vX.Y.Z` tag on it.
- [ ] Push `master` and the tag. The tag starts the GitHub release workflow.
- [ ] Confirm the macOS, Linux, Windows, and web assets are attached to the GitHub release.
- [ ] Run the current GitHub Pages deploy workflow, which preserves the independently published comic. Complete the comic bootstrap before the first site-only deployment. Verify the published site and download links.
- [ ] Confirm the itch.io page is still Draft, then run the manually approved `deploy-itch` workflow with the release tag after all four GitHub release assets exist.
- [ ] Verify the four itch.io channels and complete their clean-platform launch checks before changing the page from Draft to Public.

## Recover native assets

Use this procedure when a tag run passed the full probe gate and published the web asset, but a native build failed. Do not move, delete, or recreate the tag. The owner must approve thin LTO for the native binaries of that release.

- [ ] Record the tagged source: `git rev-parse vX.Y.Z^{commit}`.
- [ ] Push the recovery workflow to `master` if it is not there, then start ONE run: `gh workflow run release.yaml --ref master -f version=vX.Y.Z -f native_recovery=true`.
- [ ] Check provenance. The run's head SHA is the workflow revision on `master`, not the release source. The `get-version` log line `Release vX.Y.Z source: <sha>` is the tagged source and must equal the recorded SHA. The probe shards and every build and packaging job check out that SHA.
- [ ] Confirm that the run uploaded the macOS, Linux, and Windows assets, and that the web asset kept its size and upload time.
- [ ] Continue with the GitHub Pages and itch.io steps in "Publish".

A recovery run builds the native binaries with thin LTO (`CARGO_PROFILE_DIST_LTO=thin`) and does not build web. It runs the full probe gate on the tagged source again. Uploads replace native assets that have the same name. They keep the release notes, draft state, and latest state, and they set the release name to the tag. A tag push always uses the fat `dist` profile. A manual run without `native_recovery` rebuilds all four assets from the tag with the normal profiles.
