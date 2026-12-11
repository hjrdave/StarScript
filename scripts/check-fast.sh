#!/usr/bin/env bash
# Scoped checks for work in progress (#1019): fmt, then clippy and tests for only the crates this
# branch changed and the crates that depend on them. Prints one line per step, and on a failure
# only that step's error output, so passing builds and tests don't fill an agent's context.
#
#   scripts/check-fast.sh          crates changed against origin/master (committed or not)
#   scripts/check-fast.sh --all    every crate
#
# This is not the full check. Before a PR, run the six checks in AGENTS.md
# ("Before you call work done") once.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

all=false
case "${1:-}" in
  "") ;;
  --all) all=true ;;
  *)
    echo "usage: scripts/check-fast.sh [--all]" >&2
    exit 2
    ;;
esac

# Files changed against where this branch left origin/master, plus uncommitted and untracked ones.
changed_files() {
  local base
  base="$(git merge-base origin/master HEAD 2>/dev/null || echo HEAD)"
  {
    git diff --name-only "$base"
    git ls-files --others --exclude-standard
  } | sort -u
}

core=false render=false fonts=false session=false desktop=false
if $all; then
  core=true render=true fonts=true session=true desktop=true
else
  while IFS= read -r f; do
    case "$f" in
      crates/core/*) core=true ;;
      crates/render/*) render=true ;;
      crates/fonts/*) fonts=true ;;
      crates/session/*) session=true ;;
      apps/desktop/*) desktop=true ;;
      # Workspace-wide inputs: the lockfile, toolchain, lint config and bundled assets.
      Cargo.toml | Cargo.lock | rust-toolchain.toml | clippy.toml | assets/*)
        core=true render=true fonts=true session=true desktop=true
        ;;
    esac
  done < <(changed_files)
fi

# Dependents: core and fonts feed render, core feeds session, and render and session feed desktop.
if $core || $fonts; then render=true; fi
if $core; then session=true; fi
if $render || $session; then desktop=true; fi

crates=""
$core && crates="$crates starscript-core"
$fonts && crates="$crates starscript-fonts"
$render && crates="$crates starscript-render"
$session && crates="$crates starscript-session"
$desktop && crates="$crates starscript-desktop"

tmp="${TMPDIR:-/tmp}"
log_dir="$(mktemp -d "${tmp%/}/check-fast.XXXXXX")"

# Runs step $1 (the rest is the command). Prints `ok` with the time, or the step's output
# without cargo's progress lines and passing-test noise, and the path of the full log.
step() {
  local name="$1" log="$log_dir/$1.log" start
  shift
  start=$(date +%s)
  if "$@" > "$log" 2>&1; then
    echo "ok: $name ($(($(date +%s) - start))s)"
    return 0
  fi
  echo "FAILED: $name ($(($(date +%s) - start))s): $*"
  grep -vE '^[[:space:]]*(Compiling|Checking|Finished|Running|Doc-tests|Blocking|Downloaded|Downloading|Fresh|Locking|Updating) |^running [0-9]+ tests?$|^test result: ok\.|^test .* \.\.\. ok$|^[.i]+( [0-9]+/[0-9]+)?$|^[[:space:]]*$' "$log" \
    | head -n 300 || true
  echo "full log: $log"
  return 1
}

step fmt cargo fmt --all

if [ -z "$crates" ]; then
  echo "no crate changed: clippy and tests skipped"
  exit 0
fi

packages=()
for c in $crates; do packages+=(-p "$c"); done
echo "crates:$crates"
step clippy cargo clippy "${packages[@]}" --all-targets --locked -- -D warnings
step test cargo test "${packages[@]}" --locked -q
