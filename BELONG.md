# Belong's fork of agent-desktop

Belong Desktop (`Belong-Universe/agent-as-a-service`, `apps/belong-desktop`)
takes every agent-desktop crate from this fork, at a `v<upstream>-belong.<n>`
tag on the branch `belong/v<upstream>`. Each tag is an upstream release plus
the commits below, one per change, each also proposed upstream as its own PR
(same commit, rebased on upstream `main`).

## Changes on top of v1.3.1 (tag `v1.3.1-belong.2`)

1. **`chore(linux): accept any futures-util 0.3 from 0.3.33`.**
   `crates/linux` pinned `=0.3.33`; Belong Desktop's UI (gpui) needs 0.3.34,
   and Cargo keeps one 0.3.x per lockfile. agent-desktop's own lockfile is
   unchanged.
2. **`fix(linux): count actions with NActions so GetActions stays off the bus`.**
   at-spi2-atk 2.38 (Ubuntu 22.04) aborts the app inside `GetActions` (a bad
   `a(sss)` serializer, fixed in at-spi2-core `dc0dc33`); LibreOffice died on
   the first snapshot. The count now comes from `NActions` and names from
   `GetName(i)`; `GetActions` is asked only when `NActions` is unreadable or a
   `GetName` is refused.
3. **`fix(linux): don't list the children of a container with over 50,000`.**
   `GetChildren` on a LibreOffice Calc sheet asks for all 17 billion cells and
   hangs the app. Above 50,000 children the container reads as a leaf.

Changes 2 and 3 were found in Belong's OSWorld runs (b10). Each commit has
tests and passes upstream's gates (`cargo fmt`, clippy `-D warnings`, the
Linux crate's tests, `scripts/check-rust-file-size.sh`).

`v1.3.1-belong.1` was an earlier single-commit version of the same changes;
it failed upstream's format check and broke one Linux test
(`pointer_evidence_reads_bounds_and_state_once_without_children_or_actions`),
so nothing uses it.

## Moving to a new upstream release

```sh
git fetch https://github.com/vercel-labs/agent-desktop --tags
git checkout -b belong/v1.3.2 v1.3.2
git cherry-pick <each change commit still not upstream>
git tag v1.3.2-belong.1 && git push origin belong/v1.3.2 v1.3.2-belong.1
```

Drop a commit once upstream has merged it. Then move the tag in
`apps/belong-desktop/crates/platform/Cargo.toml`.
