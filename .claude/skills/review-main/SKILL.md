---
name: review-main
description: Review code that is already on main, part by part, for old bugs. Use for the weekly upkeep, or when the user asks for a review of the whole code.
---

# Review main

The review before a merge looks at the change only. This one finds what was there before, and never
holds up a merge.

1. Pick the parts: folders that one review can read whole, such as `core/`, `daemon/`,
   `gnome-extension/`, `app/src/state/`, `app/src/desktop/windows/`, or `install.sh` with `packaging/`.
   The weekly upkeep takes two, those reviewed longest ago; the user may ask for all. `review-main.md`
   in the memory of the user's project has the date and commit of the last review of each part.

2. On an up-to-date `main`, run `/code-review medium --include-pre-existing PATH` for each part.
   Without the flag it leaves out the very bugs that this is for.

3. Decide each finding as in "What gets fixed" of `REVIEW.md`. Leave out what an open issue or pull
   request already has, and what `review-trial.md` in the memory lists as minor or left.

4. Fix the real ones, the worst for users first, as in step 4 of the `merge` skill: the same kind
   everywhere, and a test that catches it. One pull request per kind.

5. What is not fixed now becomes an issue with the label `bug`, in English: what a user sees, how to get
   there, and the line of code. Not for a security problem, as `REVIEW.md` says, and not for a minor one:
   that gets one line in `review-trial.md`, so that it is not reported again.

6. Write the date and commit of each part into `review-main.md`. Without access to the memory, give them
   to the user.

Another review of the same part finds other things, so do not repeat it until nothing is found. Tell the
user which parts were reviewed, how many findings were real, wrong, left and minor, and what is still open.
