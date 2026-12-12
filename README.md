# assets

Screenshots and other images that issues and pull requests show. This branch is an orphan: it
shares no history with `master` and is never merged.

- One folder per issue or PR: `issue-<n>/` or `pr-<n>/`.
- Link to a file as `https://github.com/hjrdave/StarScript/blob/assets/issue-<n>/<file>.png?raw=true`.
- Add files with plumbing commands (`git hash-object`, `git update-index --index-info` on a
  temporary index, `git commit-tree`, `git push origin <commit>:refs/heads/assets`), so no checkout
  is touched. `docs/agents/issue-tracker.md` has the commands.
- Never make another branch for images.
