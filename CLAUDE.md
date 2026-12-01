@AGENTS.md

`AGENTS.md` (imported above) is the source of truth for this repo. This file holds only what is
specific to Claude Code; put everything else in `AGENTS.md`.

## Claiming an issue

Claim and release issues as `AGENTS.md` describes. Claude Code's hooks clean up claims for you:
when a local session quits, the SessionEnd hook releases its claims, and when a session starts,
the SessionStart hook releases the claims of sessions that crashed or were killed. So an assignee
means a session is still on the issue.

## In a cloud session

`.claude/hooks/session-start.sh` installs the pinned toolchain and fetches crates. All five
commands in "Before you call work done" run there. The container has no GPU. The hook also tries
to install lavapipe (`mesa-vulkan-drivers`) and prints `lavapipe not installed (...)` if it can't.
Check with `dpkg -s mesa-vulkan-drivers`.

- If lavapipe is installed, the render tests run on it and `golden.rs` compares golden images.
- If it is not, see "Without a GPU" in `AGENTS.md`.

## Code navigation

`.claude/settings.json` enables the `rust-analyzer-lsp` plugin from `claude-plugins-official`, so
the LSP tool gives you rust-analyzer's go-to-definition, find-references and diagnostics.
