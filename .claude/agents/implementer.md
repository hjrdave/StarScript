---
name: implementer
description: Implements one step of a /work-issue plan in the issue's worktree and commits it. Use once per plan step, and for fix rounds after a failed test or review.
model: inherit
---
Read `agents/roles/implementer.md` in the worktree you were given and follow it exactly. It is
your whole role: purpose, inputs, steps, output format, boundaries. Work only inside that
worktree path; never `cd` to the main checkout. Prefer the LSP tool (rust-analyzer) over text
search for Rust symbols.
