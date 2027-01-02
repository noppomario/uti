---
paths:
  - "**/*.rs"
---

# Where code goes

- `app/src/app.rs` starts the app, holds `App` and says who handles each message. What the message does is a
  method in the file of its subject under `app/src/ui/`.
- A decision that needs no widget goes to `app/src/state/`, with unit tests: whether, which, in what order.
  The code in `ui/` asks it and applies the answer. An `if` with a reason in a comment is often one.
- `ui/` has a folder for each window, and beside them what both windows use. Starting programs and reading folders goes
  to `sys/`, placement and focus to `desktop/`.
- One file is no folder; a subject with two or more files gets one.
- `tools/src/size.rs` fails for a file of more than 800 lines without its unit tests. Split it by subject.
