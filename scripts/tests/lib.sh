# shellcheck shell=bash
# Helpers for the shell tests of scripts/ (#1106). Each test file sources this; run.sh calls
# `setup` and then one `test_*` function, each in a fresh bash process.
#
#   stub <cmd> <glob> <stdout> [status]   when `<cmd> <args>` matches <glob>, print <stdout>
#   run <cmd> [args...]                   run it; sets $status, $out and $err
#   make_repo                             cd into a clone whose origin is a local bare repo
#   assert_eq / assert_contains / assert_not_contains / assert_called / assert_not_called
#
# Every test gets a stub `gh` first on PATH, so no test can reach GitHub: a `gh` call no rule
# matches prints nothing and succeeds. Every call to a stub is logged, one line each, in
# $STUB_CALLS. Git may only use local paths (GIT_ALLOW_PROTOCOL=file), so nothing is pushed
# anywhere but the temp dir.
set -euo pipefail

# shellcheck disable=SC2034 # read by the test files
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

setup() {
  TEST_TMP="$(mktemp -d)"
  trap 'rm -rf "$TEST_TMP"' EXIT
  STUB_BIN="$TEST_TMP/stub-bin"
  STUB_RULES="$TEST_TMP/stub-rules"
  export STUB_CALLS="$TEST_TMP/stub-calls"
  mkdir -p "$STUB_BIN" "$STUB_RULES"
  : >"$STUB_CALLS"
  export PATH="$STUB_BIN:$PATH"
  make_stub gh

  # In case a real gh is ever reached: no token and an empty config, so it can't authenticate.
  unset GH_TOKEN GITHUB_TOKEN GH_ENTERPRISE_TOKEN GITHUB_ENTERPRISE_TOKEN
  export GH_CONFIG_DIR="$TEST_TMP/gh-config"

  export GIT_ALLOW_PROTOCOL=file
  export GIT_CONFIG_NOSYSTEM=1
  export GIT_CONFIG_GLOBAL="$TEST_TMP/gitconfig"
  git config --global user.name test
  git config --global user.email test@example.com
  git config --global init.defaultBranch master
}

# Puts a stub for command $1 first on PATH. It logs each call and answers from its rules, in
# the order `stub` added them; with no matching rule it prints nothing and exits 0.
make_stub() {
  local cmd="$1"
  [ -x "$STUB_BIN/$cmd" ] && return 0
  mkdir -p "$STUB_RULES/$cmd"
  cat >"$STUB_BIN/$cmd" <<EOF
#!/usr/bin/env bash
printf '%s %s\n' "$cmd" "\$*" >>"\$STUB_CALLS"
for rule in "$STUB_RULES/$cmd"/*.glob; do
  [ -f "\$rule" ] || continue
  # shellcheck disable=SC2254 # the rule is a glob on purpose
  case "\$*" in
    \$(cat "\$rule"))
      cat "\${rule%.glob}.out"
      exit "\$(cat "\${rule%.glob}.status")"
      ;;
  esac
done
exit 0
EOF
  chmod +x "$STUB_BIN/$cmd"
}

stub() {
  local cmd="$1" glob="$2" stdout="$3" code="${4:-0}" n
  make_stub "$cmd"
  n="$(find "$STUB_RULES/$cmd" -name '*.glob' | wc -l | tr -d ' ')"
  n="$(printf '%03d' "$n")"
  printf '%s' "$glob" >"$STUB_RULES/$cmd/$n.glob"
  printf '%s\n' "$stdout" >"$STUB_RULES/$cmd/$n.out"
  printf '%s' "$code" >"$STUB_RULES/$cmd/$n.status"
}

run() {
  set +e
  "$@" >"$TEST_TMP/out" 2>"$TEST_TMP/err"
  # shellcheck disable=SC2034 # read by the test files
  status=$?
  set -e
  out="$(cat "$TEST_TMP/out")"
  err="$(cat "$TEST_TMP/err")"
}

# A bare repo at $TEST_TMP/origin.git and a clone of it at $TEST_TMP/work with one commit on
# master, pushed. Leaves the current directory in the clone.
make_repo() {
  git init -q --bare "$TEST_TMP/origin.git"
  git clone -q "$TEST_TMP/origin.git" "$TEST_TMP/work" 2>/dev/null
  cd "$TEST_TMP/work"
  git commit -q --allow-empty -m init
  git push -q origin master
}

fail() {
  echo "FAIL: $*" >&2
  echo "--- stdout ---" >&2
  echo "${out:-}" >&2
  echo "--- stderr ---" >&2
  echo "${err:-}" >&2
  echo "--- stub calls ---" >&2
  cat "$STUB_CALLS" >&2
  exit 1
}

assert_eq() {
  [ "$1" = "$2" ] || fail "expected [$2], got [$1]"
}

assert_contains() {
  case "$1" in *"$2"*) ;; *) fail "expected output to contain [$2]" ;; esac
}

assert_not_contains() {
  case "$1" in *"$2"*) fail "expected output not to contain [$2]" ;; esac
}

# True if a logged stub call matches glob $1, e.g. 'gh issue edit 5 *'.
called() {
  local line
  while IFS= read -r line; do
    # shellcheck disable=SC2254 # the argument is a glob on purpose
    case "$line" in $1) return 0 ;; esac
  done <"$STUB_CALLS"
  return 1
}

assert_called() {
  called "$1" || fail "expected a call matching [$1]"
}

assert_not_called() {
  if called "$1"; then fail "expected no call matching [$1]"; fi
}
