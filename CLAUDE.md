# uti

Clipboard manager and app launcher in one popup, for Linux (Fedora, Ubuntu, Arch, Omarchy; GNOME, KDE
Plasma, Hyprland and Sway on Wayland) and Windows 11. Opened by double Ctrl, a key binding or the mouse.
Components:

- `app/` - GTK4 / libadwaita app (`uti`); pure, unit-tested UI logic in `app/src/state/`;
  desktop integration in `app/src/desktop/` (`gnome.rs`, `wayland/`, `windows/`), OS services in
  `app/src/sys/<service>/{linux,windows}.rs`
- `core/` - `uti-core`: double Ctrl / double click / virtual-key logic shared by app and daemon
- `daemon/` - `uti-daemon`: evdev double-Ctrl and mouse triggers (needs `input` group)
- `gnome-extension/` - "uti for GNOME": positioning, always-on-top, clipboard watch,
  panel menu (D-Bus `Shell1` service)
- `e2e/` - `uti-e2e`: scenarios that use uti like a person would, tests of `cargo test`; the program
  that runs them on Windows
- `tools/` - what the merge gate runs: `src/` (`uti-tools`: which jobs in which containers, results,
  releases, stores, and tests that the docs are true), `ci/` (packages of the containers), `e2e/`
  (runs the scenarios on every desktop of Linux; `spec.toml` lists what works), `readme/`
- `packaging/` - COPR, PPA, Arch (OBS), winget, Scoop, zip; `install.sh` picks the repository
- `docs/` - `guide/` is for users, one subject per page, in lower case. In capitals beside it, as in
  the root: what holds for the whole project, for those who work on it. Pictures of the README in `assets/`

Details: [ARCHITECTURE](docs/ARCHITECTURE.md) (components, D-Bus, file locations),
[DEVELOPMENT](docs/DEVELOPMENT.md) (setup, CI, release, packaging),
[README](README.md) (installation, first steps), [guide](docs/guide/) (keys,
desktops, settings files), [PRODUCT](docs/PRODUCT.md) (what uti wants to be; read it
before proposing a feature), [SECURITY](SECURITY.md) (threat model). Rules for one part are in
`.claude/rules/`. Past decisions and their reasons: [docs/adr/](docs/adr/).

## Commands

Tools: Rust via rustup (`rust-toolchain.toml`), everything else via mise (`mise.toml`,
`mise.lock`). One-time: `mise install && just setup`.

```bash
just ci          # lint, deny and tests; run before committing. The gate adds packages and desktops
just fmt         # format everything
just test        # cargo test --workspace
just e2e FILE    # a scenario of tools/e2e in a headless desktop; pictures in target/e2e/
just run         # app in a config sandbox (app/run-dev.sh)
just rpm         # SRPM + RPMs into dist/ (once: sudo dnf builddep packaging/uti.spec)
just bump X.Y.Z  # set the release version (used by the release skill)
```

## Rules

- No new dependency without the user's explicit yes: a language, runtime, library, tool, action or
  package that only CI installs. Ask first, with the reason and the way without it. Prefer what is
  already here, and remove what is no longer needed. Tools are pinned in `mise.toml`.
- English only in code, comments, docs and commit messages. Terminal output ASCII only.
- No personal information in commits or files.
- TDD: write the failing test first. UI logic goes in `app/src/state/` (no GTK types), with unit
  tests; `app.rs` / `ui.rs` only apply state, and scenarios in `e2e/` check what the user sees.
- Use what you changed before you commit it: the `verify` skill, also without a screen.
- Rust doc comments on public items; no comments that restate the code.
- Recipes fail when a tool is missing (point to `mise install`); never skip checks silently.
- Docs are concise and not duplicated: one fact lives in one file.
- A commit that changes what uti does, or how it is built, also changes every sentence that it makes
  untrue. "Docs" in [REVIEW.md](REVIEW.md) says where to look and for what. What a test can compare with the
  code goes into `tools/src/docs.rs`.

## Git

- Trunk-based: short-lived `claude/*` branches, PRs to `main`. `Merge gate` is the only
  required check.
- Merge only with the `merge` skill: a review that follows [REVIEW.md](REVIEW.md), the list of what
  no check sees, comes first.
- Conventional Commits (`feat fix perf refactor docs test style build ci chore`), checked by
  the lefthook commit-msg hook. pre-commit formats staged files; pre-push runs
  `just ci`.
- One push, one run of CI. Commit as often as you like, but push only when the change is complete:
  `just ci` passes, the `verify` skill is done, the review's findings are fixed, and follow-up work
  for the same pull request is in. Never push to see what CI says, or while a run is going, unless
  that run is already red: then collect all its failures and fix them in one push.
- Related changes go into one pull request.
- Releases: the release skill opens `release/vX.Y.Z`; merging it tags the release and
  publishes it everywhere (`release.yml`).
