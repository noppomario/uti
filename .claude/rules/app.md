---
paths:
  - "app/**"
  - "e2e/**"
  - "tools/e2e/**"
---

# Behavior and its scenarios

- A feature is done when `tools/e2e/spec.toml` has a line for it and a scenario checks what the user
  sees, on every desktop or with a reason under `[unchecked]`.
- A new operation (message, menu entry, key) that no scenario uses fails the gate. Write the scenario;
  `[unused]` is only for what cannot happen there.
- Scenarios wait for a state (`check` in Rust, `waitFor` and `settled` in JavaScript), never for a time alone. A check that failed once
  on a slow runner has a cause: read `uti.log` and the pictures before changing anything.
- `snapshot` takes the pictures that are compared with main's: a new widget or state gets one, in
  `tools/e2e/look.js` if size, color or language matter to it. Nothing in them may depend on the time.
- What opens apps or links goes through `sys::dry_open`, so that scenarios can see it.
