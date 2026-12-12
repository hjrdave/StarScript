#!/usr/bin/env bash
# Runs the shell tests for scripts/ (#1106). Run it when a change touches scripts/.
#
#   scripts/tests/run.sh                    every scripts/tests/test_*.sh
#   scripts/tests/run.sh <test file>...     only those files
#
# A test file sources lib.sh and defines `test_*` functions. Each runs in its own bash process
# with a fresh temp dir and a stub `gh` (see lib.sh), so tests never reach GitHub. Prints one
# FAIL line per failing test followed by its output, then a count; exits 1 if any test failed.
# No -e: a failing test is counted, not fatal.
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"

files=("$@")
if [ ${#files[@]} -eq 0 ]; then
  files=("$here"/test_*.sh)
fi

passed=0
failed=0
for file in "${files[@]}"; do
  tests="$(bash -c 'source "$1" && declare -F' _ "$file" | awk '$3 ~ /^test_/ { print $3 }')"
  if [ -z "$tests" ]; then
    echo "FAIL $file: no test_* functions found"
    failed=$((failed + 1))
    continue
  fi
  for t in $tests; do
    if output="$(bash -c 'source "$1"; setup; "$2"' _ "$file" "$t" 2>&1)"; then
      passed=$((passed + 1))
    else
      echo "FAIL $(basename "$file"): $t"
      printf '%s\n' "$output" | sed 's/^/    /'
      failed=$((failed + 1))
    fi
  done
done

echo "$passed passed, $failed failed"
[ "$failed" -eq 0 ]
