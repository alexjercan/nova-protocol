# Nova Protocol docs/

`docs/` is the SOURCE of the developer book - an mdbook configured by
`book.toml` at the repo root and published at
`https://alexjercan.github.io/nova-protocol/dev/` by the pages deploy.

- Build: `nix develop --command mdbook build` (output in `book/`, gitignored).
- Chapters are listed in `SUMMARY.md`; `mermaid` fences render via
  mdbook-mermaid (assets installed at the repo root).
- Start at `introduction.md`; the documentation map is
  `keeping-docs-in-sync.md`.

This README is for the source folder. It is not a chapter. See
`keeping-docs-in-sync.md` for the chapter coverage rule.
