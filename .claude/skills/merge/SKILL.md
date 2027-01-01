---
name: merge
description: Review and merge a pull request of uti. Use before every merge into main, also when the user only says "merge it" or approved merging earlier.
---

# Merge a Pull Request

`N` is its number. Needs the user's approval to merge; being told to finish a change with a PR is not one.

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
