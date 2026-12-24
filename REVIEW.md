# Review instructions

Nobody tries a change by hand before it is merged. The merge gate proves what a machine can
([DEVELOPMENT](docs/DEVELOPMENT.md#ci)); a review looks for the rest, listed here.

## Severity

Important, besides bugs that users meet:

- a change of behavior that no check would notice, or a check that passes without it
- a sentence in the docs that is no longer true, or a missing one that users need
- personal information, or what a user copied or typed, in a log, a commit or a file

Wording, names and style are Nits: at most three.

Leave out what the gate reports by itself: formatting, lint, dead links, names of files, recipes,
jobs and options in the docs, features and operations without a check. Leave out dated records
(`docs/adr/`, `CHANGELOG.md`) that were true when written.

Name the evidence: the line of code that makes a sentence wrong, or the input that breaks the code.

## Tests

- New or changed behavior has a line in `tools/e2e/spec.toml` and a scenario, or a unit test for
  `app/src/state/` and `core/`. Its text says what a user sees, and the scenario checks that and not
  only that something ran.
- The expectation is right. A test changed together with the code may only repeat the mistake: compare
  it with the docs, the pull request and the ADRs.
- A fix has a test that fails without it.
- A reason in `[unchecked]`, `[unused]`, `blocks.toml` or a list of exceptions is true, and nothing
  was added there just to pass.
- Scenarios wait for a state, not for a time.

## Docs

Read the sentences about what changed, also in files that the change does not touch. Search for the
feature's name in `README.md`, `docs/`, `app/packaging/` (metainfo) and the texts of the app
(`app/data/i18n/`).

- They still describe what uti does: steps, defaults, keys, limits, supported systems.
- A new feature, option or key that users have to know is in `README.md`.
- The same fact is not stated in a second file.
- A decision that a later reader would question has an ADR; one that is overturned says so.

## Look

No machine compares pictures. For a change of `app/src/ui.rs`, other widgets or `app/data/*.css`:

- Each `theme.size`, light and dark, and both languages still fit: longer Japanese or English texts,
  long file names, an empty list.
- If you can run it, take screenshots before and after (`just e2e`, `target/e2e/*/*.png`) and look
  at them. If not, say in the review that the look was not checked.

## Systems

- What works on GNOME also works on KDE, Sway, Hyprland, Ubuntu and Windows, or the docs say it does not.
- A setting or file of an older uti still loads, and nothing of the user is lost when a file is broken,
  busy or read-only.
- What only a release or the weekly run does (`release.yml`, stores, installation from the real hosts)
  still fits the change: pull requests rehearse it, but cannot publish.
