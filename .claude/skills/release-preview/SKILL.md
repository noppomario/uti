---
name: release-preview
description: Preview changes for the next release. Triggers on "release preview", "changelog preview", "what's in next release". To make a release, use the release skill.
---

# Release Preview

Display unreleased changes since the last published release (a tag may have failed to publish).

## Workflow

1. Get its tag: `gh api repos/noppomario/uti/releases/latest --jq .tag_name`
2. List commits since then: `git fetch origin main --tags`, `git log --oneline <tag>..origin/main --no-merges`
3. Summarize: feature count, fix count, overall assessment

## Output Format

- Categorized change list (Features, Fixes, Refactor, etc.)
- Commit hash and description for each change
- Summary assessment (user-facing vs developer-focused changes)
- Prompt to run `/release` skill if user wants to proceed
