---
name: merge
description: Review and merge a pull request of uti. Use before every merge into main, also when the user only says "merge it" or approved merging earlier.
---

# Merge a Pull Request

`N` is its number. Needs the user's approval to merge; being told to finish a change with a PR is not one.
Only Dependabot's have it already, see the end.

Steps 1 to 4 come before the push, also before the first one, so that CI runs once, on the final commit.

1. `git fetch origin main`: the review reads `REVIEW.md` from there.

2. Run `/code-review medium main...HEAD`, or `N` if all of it is pushed. In a cloud thread of a project it may say that it did not follow
   `REVIEW.md`. So in any case go through that file yourself for this change, point by point.

3. Does the change add a dependency (`Cargo.toml`, `mise.toml`, an action, a package or download in CI or
   in a container, a new language)? Without the user's yes to that very one, stop and ask.

4. Decide each finding as in "What gets fixed" of `REVIEW.md`: fixed, wrong, left, moved or minor,
   with the reason. One that is left or minor gets its closed issue, unless it has one.
   Check it in the code or in a run first; a finding is a claim. To fix one:

   - Search all of uti for the same kind of problem, and fix that too. What `main` already had and the
     change does not touch is moved, and does not hold up this one.
   - Add what would have caught the kind, not only this case: a test, a scenario or a lint that is
     already here. Nothing can? Add a line to `REVIEW.md`.

   Then review only the new commits (`/code-review low OLD..HEAD`), and decide again. If the third
   review still finds something Important, stop patching: the approach is the problem. Make it simpler or
   split the change, and tell the user.

5. Make the title and text of the PR true for what it now does. Add a section `Review`: how many
   reviews and findings, what was fixed, and each finding that was wrong, left, moved or minor, with the reason (not
   security problems of a released uti, see `REVIEW.md`).
   A PR with an undecided finding is not merged.

6. Push once, and wait for `Merge gate` on that commit. Red: wait for the other jobs too, find the
   cause of each failure, and fix them all in one push. Never skip or loosen a check.
   One re-run at most, and only for trouble outside uti. Red for the look alone: the user has to approve
   the pictures ("Look" in `REVIEW.md`), then run it again.

7. Merge that very commit:

   ```bash
   gh api -X PUT repos/noppomario/uti/pulls/N/merge -f merge_method=merge -f sha=$(git rev-parse HEAD)
   ```

Tell the user what the review found, what was left and why, and what was not checked (the look, a system without a check).

## Updates by Dependabot

The user approved these from now on (ADR-066), without a release. One at a time, merge a PR of `dependabot[bot]` if all of
this is true; otherwise leave it open and tell the user what is in the way:

- Only Dependabot's commits are in it, besides merges of `main`, and they change versions only.
- No package is new in `Cargo.lock`, and no action is new. Step 3 holds here as well.
- The SHA of an action is the one its own repository has for the tag in the comment (`git ls-remote`, with `^{}` for
  an annotated tag).
- The release notes of every version in between, read at the source and not only in the PR, have nothing that
  breaks what uti uses. No security advisory is open for the new version.
- The review has no finding, and every check of the head commit is done and green, also those that `Merge gate`
  does not wait for (`codeql.yml`, `images.yml`), without an approval of the look.
- For an action in a workflow or job that did not run on the PR: a run of `ci.yml` by hand on the branch is green. What
  only `release.yml` does cannot be tried, so compare the inputs and outputs it uses with the release notes.

A branch behind `main` is updated first, which runs CI again. GitHub makes that commit, so take its SHA from there,
for this, for the checks and for step 7:

```bash
sha=$(gh api repos/noppomario/uti/pulls/N --jq .head.sha)
gh api -X PUT repos/noppomario/uti/pulls/N/update-branch -f expected_head_sha="$sha"
```

Dependabot's text stays as it is: the review goes into the report to the user, not into a section of the PR.
