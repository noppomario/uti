---
name: release
description: Release workflow for uti project. Use when user says "release", "create release", "bump version", "publish version", or wants to prepare a new version for distribution.
---

# Release Workflow

Create a new release for uti (GTK app + daemon).

Release is created from `main`. Ensure all features for the release are merged to `main` first.

## Steps

Open the release PR with the user's `gh` (`X.Y.Z` = new version):

```bash
git fetch origin
git switch -c release/vX.Y.Z origin/main
just bump X.Y.Z
# add the version to CHANGELOG.md, see below
git commit -am "chore: bump version to X.Y.Z"
git push -u origin release/vX.Y.Z
gh pr create --base main --title "chore: bump version to X.Y.Z" --body "Release vX.Y.Z"
```

Then use the `merge` skill, once the user has seen the notes: merging publishes. The review compares
the notes with what changed.

When CI passes and the PR merges, `release.yml` builds and checks the Windows zips and
`.deb` files, tags the merge commit (`vX.Y.Z`, with `GITHUB_TOKEN`), creates the GitHub Release with them
and the first section of `CHANGELOG.md`, and then triggers the COPR build via the `COPR_WEBHOOK_URL` secret. If no
COPR build starts, look at the workflow run first: a failed build publishes nothing. COPR builds the packages from `packaging/uti.spec`.

Then run `.claude/skills/release/wait-copr.sh X.Y.Z` in the background (exit 0: COPR
build succeeded, 1: failed, 2: timed out after 120 min). When it exits, report the
result with a push notification if available (it reaches mobile), including the COPR
build link on failure.

Then remind the user of the Microsoft Store, with the link to the run's artifact `store-windows` and a text
for what is new in both languages: only the user can submit it (docs/DEVELOPMENT.md, "Microsoft Store").

## Release Notes

Add a `## X.Y.Z` section at the top of `CHANGELOG.md` (rules: docs/DEVELOPMENT.md, "Creating a Release"). Start at the last
*published* release (`gh api repos/noppomario/uti/releases/latest --jq .tag_name`), not at the last tag:

1. Read every commit since then with its body (`git log --no-merges vA.B.C..origin/main`) and the
   merged PR descriptions. `build` commits count too: packages are user-visible.
2. For each fix, check in that release's code that it had the bug. Leave out the others.
3. Compare with `git diff vA.B.C origin/main -- README.md`: every new feature there is in the notes.
4. Show the user the notes in their language before the PR merges.

## Version Format

`MAJOR.MINOR.PATCH` - Semantic versioning (e.g., `0.2.0`)

`just bump` changes `Cargo.toml` (`[workspace.package] version`), `Cargo.lock` and the AppStream `<releases>` list in `app/packaging/io.github.noppomario.uti.metainfo.xml`.

## Alternative: Manual Tag Push

Pushing a `vX.Y.Z` tag also runs the release (no version bump):

```bash
git tag vX.Y.Z
git push origin vX.Y.Z
```
