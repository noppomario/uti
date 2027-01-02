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

Report a kind of problem once, with every place that has it, not one place per review. After a fix,
review the fix and what it can break, not the rest of the change again.

## What gets fixed

Every finding ends in one of five ways, so that a review comes to an end:

- **Fixed**, if it is real. The default, also for a small one.
- **Wrong**: the code or a run shows that it cannot happen.
- **Left**: real, but clearly rare, and handling it would make the code complicated. Both have to be
  true. Closed at once as an issue, see below.
- **Moved**: real, but `main` already had it and the change does not touch it, or it cannot be fixed
  here yet, such as a bug of GTK. It gets a pull request of its own or an issue.
- **Minor**: `main` already had it, and all three are true: nothing is lost, no wrong thing starts, no
  security or setting of the system is at stake; it takes rare timing or an unusual use; and doing it
  again puts it right. Closed at once as an issue, see below. When in doubt, it is not minor.
  What a change brings in itself is never minor.

Lost data, a leak or a crash is left, or moved to an issue, only if the user agrees.

A security problem that a released uti has is not described in public before its fix is released: not in
a pull request, a commit, an issue or this file. Tell the user, who decides how it is fixed.

### Known and not fixed

What is left or minor is a closed issue with the labels `bug` and `wontfix`. It says what a user sees,
where in the code (file and function), why it is not fixed, and what would change that. One bug per issue.

Before a finding gets an issue, or is reported as new, read all open issues and all of these, whole: a
search for words misses the same bug in other words.

```bash
gh api 'repos/noppomario/uti/issues?state=closed&labels=wontfix&per_page=100&page=1' \
  --jq '.[] | "#\(.number) \(.title)\n\(.body)\n"'   # and page=2, until nothing comes
```

A bug that is there is not reported or filed again. Reopen it only if it turns out to be worse than the
issue says, or if a user reports it, and fix it then.

What the threat model accepts is in [SECURITY](SECURITY.md), and is no finding either.
`uti --setup` turns the GNOME extension on again on purpose.

## Tests

- New or changed behavior has a line in `tools/e2e/spec.toml` and a scenario, or a unit test for
  `app/src/state/` and `core/`. Its text says what a user sees, and the scenario checks that and not
  only that something ran, or that the log says it will.
- The expectation is right. A test changed together with the code may only repeat the mistake: compare
  it with the docs, the pull request and the ADRs.
- A fix has a test that fails without it.
- A reason in `[unchecked]`, `[unused]`, `blocks.toml` or a list of exceptions is true, and nothing
  was added there just to pass.
- Scenarios wait for a state, not for a time.

## Structure

- New code is where [the rules](.claude/rules/structure.md) say. `app.rs` still only starts, receives and hands on.
- A decision that could be tested without a screen is in `app/src/state/` and is tested there, not in the middle of
  code for widgets.
- The same decision is not made in a second place.

## Docs

Read the sentences about what changed, also in files that the change does not touch. Search for what
the change takes away as well as for what it adds: the old key, button, limit or way, in the words that
a person would use. Search all of `README.md`, `CLAUDE.md`, `SECURITY.md`, `docs/`, `app/packaging/`
(metainfo) and the texts of the app (`app/data/i18n/`); one page that is right proves nothing about the others.

- They still describe what uti does: steps, defaults, keys, limits, supported systems.
- A new feature, option or key that users have to know is in `README.md`, or in the page of `docs/guide/` for its details.
- A decision of the user about what uti is, for whom or on which systems is in [PRODUCT](docs/PRODUCT.md)
  and the first lines of `README.md` and `CLAUDE.md`.
- The steps in [DEVELOPMENT](docs/DEVELOPMENT.md), those by hand too, can still be done.
- The same fact is not stated in a second file.
- `CLAUDE.md`, `.claude/rules/` and the skills still say how work is done here; nothing in them repeats
  what the code or a check says by itself.
- A decision that a later reader would question has an ADR; one that is overturned says so.

## Purpose and security

- A new feature or option fits [PRODUCT](docs/PRODUCT.md), and what it needs is worth it there.
- The threat model in [SECURITY](SECURITY.md) still holds: new input from outside is on its list, and
  nothing it accepts is reported again.

## Look

The comment with the results of the desktops lists the pictures that differ from main, with a page to
see them. The gate stays red until the user has approved them:

- Each listed picture is meant to change, and the new one looks right. None is listed that the change
  has nothing to do with: find out why, and do not ask the user to approve it.
- Only then show the user the old and new pictures, a few that stand for all, and say what changed. An
  answer to these pictures is the approval; an earlier one, or being told to merge, is not. Never decide
  it yourself.
- Write the line `Look approved: ID` from the report in a comment on the pull request, then run the
  failed jobs again (`gh api -X POST repos/noppomario/uti/actions/runs/RUN/rerun-failed-jobs`). Other
  pictures have another ID, and need another answer.
- A new widget or state is in a picture: the scenario `look` takes them in each `theme.size`, light and
  dark, in both languages.
- Look at the pictures. If the page cannot be opened, it is in the log of the job "Results by desktop",
  in Base64.

## Systems

- What works on GNOME also works on KDE, Sway, Hyprland, Ubuntu and Windows, or the docs say it does not.
- A setting or file of an older uti still loads, and nothing of the user is lost when a file is broken,
  busy or read-only.
- What only a release or the weekly run does (`release.yml`, stores, installation from the real hosts)
  still fits the change: pull requests rehearse it, but cannot publish.
