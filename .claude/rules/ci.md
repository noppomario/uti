---
paths:
  - ".github/**"
  - "tools/ci/**"
  - "tools/src/**"
  - "tools/readme/**"
  - "packaging/**"
---

# CI

- The goal is five minutes for a pull request, waiting included. Compare the times of the run with
  those of `main` before and after; a new check comes with time saved elsewhere.
- 20 jobs run at a time. More jobs can make a run slower: prefer a step in a job that exists.
- What only the weekly run or a release does breaks unseen: after changing it, start `ci.yml` by
  hand on the branch.
- A new kind of file gets a rule in `tools/src/jobs.rs`: the jobs that read it, no others. Text that only
  describes uti in a store is in `tools/src/words.rs`.
- The job that ends last decides how long a run takes. Look at what it waits for, then at its steps:
  a step that only informs must not hold up the gate.
