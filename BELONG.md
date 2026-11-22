# Belong's fork of agent-desktop

[vercel-labs/agent-desktop](https://github.com/vercel-labs/agent-desktop)
(Apache-2.0) as Belong Desktop builds it. Each `vX.Y.Z-belong.N` tag is the
upstream tag `vX.Y.Z` plus one commit with the changes below; nothing else
differs.

1. **`crates/linux/Cargo.toml`: `futures-util` is `0.3.33`, not `=0.3.33`.**
   gpui needs 0.3.34, and a lockfile holds one 0.3.x.
2. **`GetActions` (Linux).** at-spi2-atk 2.38 (Ubuntu 22.04) aborts the app
   on `GetActions` (a bad `a(sss)` serializer, fixed upstream in at-spi2-core
   `dc0dc33`); LibreOffice died on the first snapshot. Actions are counted
   with the `NActions` property and named one by one instead.
3. **Huge containers (Linux).** `GetChildren` on a LibreOffice Calc sheet asks
   for all 17 billion cells: the app grows past the machine's memory and stops
   answering. A container with more than 50,000 children is read as a leaf.

Changes 2 and 3 were found and validated in Belong's OSWorld runs. Neither is
upstream as of 2026-11-22.

## Upgrading

```sh
git fetch https://github.com/vercel-labs/agent-desktop --tags
git checkout -b belong/vX.Y.Z vX.Y.Z
git cherry-pick <the belong commit of the previous tag>
git tag vX.Y.Z-belong.1 && git push origin belong/vX.Y.Z vX.Y.Z-belong.1
```

Drop a change once upstream has it, then move the tag in Belong Desktop's
`crates/platform/Cargo.toml` and run `cargo update -p agent-desktop-ffi`.
