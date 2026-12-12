# Claude Code sessions: local and cloud

Setup that only Claude Code sessions need, moved out of `CLAUDE.md` (#1118). Other agents can skip it.

## In a local session

Install [sccache](https://github.com/mozilla/sccache) (`brew install sccache`). Each worktree has
its own `target/`, so without it every new worktree compiles all dependencies from scratch. When
`sccache` is on the `PATH`, `.claude/hooks/session-start.sh` sets `RUSTC_WRAPPER=sccache` for the
session's commands, so worktrees share compiled dependencies. `sccache --show-stats` shows the
hits. Without sccache nothing changes.

## In a cloud session

`.claude/hooks/session-start.sh` installs the pinned toolchain and fetches crates. All six
commands in `AGENTS.md`, "Before you call work done", run there. The container has no GPU. The
hook also tries to install lavapipe (`mesa-vulkan-drivers`) and prints `lavapipe not installed (...)`
if it can't. Check with `dpkg -s mesa-vulkan-drivers`.

- If lavapipe is installed, the render tests run on it and the `golden` test binary compares golden images.
- If it is not, see "Without a GPU" in `crates/render/AGENTS.md`.
