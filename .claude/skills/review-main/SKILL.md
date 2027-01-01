---
name: review-main
description: Review code and docs that are already on main, part by part, for old bugs and old sentences. Use for the weekly upkeep, or when the user asks for a review of the whole code.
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

   Also read the docs each week, whole: `README.md`, `CLAUDE.md`, `SECURITY.md`, `docs/` without `adr/`,
   and `.claude/`. Compare each sentence with the code, first those about what changed since their last
   review (`git log COMMIT..`). A review of changes misses a sentence that no change touched.

3. Read the open issues and those that are known and not fixed, as `REVIEW.md` says, and leave out what is
   there. Decide each other finding as in "What gets fixed" of `REVIEW.md`.

4. Fix the real ones, the worst for users first, as in step 4 of the `merge` skill: the same kind
   everywhere, and a test that catches it. One pull request per kind.

5. What is not fixed now becomes an issue with the label `bug`, in English: what a user sees, how to get
   there, and the line of code. One that is left or minor also gets `wontfix` and is closed at once as not
   planned, with the text that `REVIEW.md` asks for. Not for a security problem, as `REVIEW.md` says.

6. Write the date and commit of each part into `review-main.md`. Without access to the memory, give them
   to the user.

Another review of the same part finds other things, so do not repeat it until nothing is found. Tell the
user which parts were reviewed, how many findings were real, wrong, known already, and closed as
left or minor, and what is still open.
