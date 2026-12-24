---
name: merge
description: Review and merge a pull request of uti. Use before every merge into main, also when the user only says "merge it" or approved merging earlier.
---

# Merge a Pull Request

`N` is its number. Needs the user's approval to merge; being told to finish a change with a PR is not one.

1. `git fetch origin main`: the review reads `REVIEW.md` from there.

2. Run `/code-review medium N`. It follows `REVIEW.md`; go through that list for this change also
   where the review found nothing, and look at the pictures if the look changed.

3. Fix what is real, with the test that would have caught it. No test can? Add a line to `REVIEW.md`.
   After a fix that changes behavior, review the new commits (`/code-review low OLD..HEAD`).

4. Make the title and text of the PR true for what it now does.

5. Wait for `Merge gate` on the last commit. Red: find the cause, never skip or loosen a check.
   One re-run at most, and only for trouble outside uti.

6. Merge that very commit:

   ```bash
   gh api -X PUT repos/noppomario/uti/pulls/N/merge -f merge_method=merge -f sha=$(git rev-parse HEAD)
   ```

Tell the user what the review found and what was not checked (the look, a system without a check).
