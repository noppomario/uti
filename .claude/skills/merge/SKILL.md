---
name: merge
description: Review and merge a pull request of uti. Use before every merge into main, also when the user only says "merge it" or approved merging earlier.
---

# Merge a Pull Request

`N` is its number. Needs the user's approval to merge; being told to finish a change with a PR is not one.

1. `git fetch origin main`: the review reads `REVIEW.md` from there.

2. Run `/code-review medium N`. In a cloud thread of a project it may say that it did not follow
   `REVIEW.md`. So in any case go through that file yourself for this change, point by point.

3. Does the change add a dependency (`Cargo.toml`, `mise.toml`, an action, a package or download in CI or
   in a container, a new language)? Without the user's yes to that very one, stop and ask.

4. Fix what is real, with the test that would have caught it. No test can? Add a line to `REVIEW.md`.
   After a fix that changes behavior, review the new commits (`/code-review low OLD..HEAD`).

5. Make the title and text of the PR true for what it now does.

6. Wait for `Merge gate` on the last commit. Red: find the cause, never skip or loosen a check.
   One re-run at most, and only for trouble outside uti.

7. Merge that very commit:

   ```bash
   gh api -X PUT repos/noppomario/uti/pulls/N/merge -f merge_method=merge -f sha=$(git rev-parse HEAD)
   ```

Tell the user what the review found and what was not checked (the look, a system without a check).
