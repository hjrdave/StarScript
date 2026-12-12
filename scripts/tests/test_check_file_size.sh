# shellcheck shell=bash
# Tests for scripts/check-file-size.sh. Run with scripts/tests/run.sh.
# shellcheck source-path=SCRIPTDIR source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

# A repo with the script, an allowlist holding the given lines, and nothing else.
file_size_repo() {
  make_repo
  mkdir -p scripts
  cp "$REPO/scripts/check-file-size.sh" scripts/
  printf '%s\n' "# path and line count" "$@" >scripts/file-size-allowlist.txt
}

# Writes $1 lines to file $2 and stages it.
write_lines() {
  mkdir -p "$(dirname "$2")"
  seq "$1" >"$2"
  git add "$2"
}

test_passes_on_files_at_the_limit() {
  file_size_repo
  write_lines 1000 crates/core/src/a.rs
  run scripts/check-file-size.sh
  assert_eq "$status" 0
  assert_contains "$out" "ok:"
}

test_fails_on_a_file_over_the_limit() {
  file_size_repo
  write_lines 1001 crates/core/src/a.rs
  run scripts/check-file-size.sh
  assert_eq "$status" 1
  assert_contains "$out" "crates/core/src/a.rs: 1001 lines, over the 1000-line limit"
}

test_fails_on_a_new_untracked_file_over_the_limit() {
  file_size_repo
  mkdir -p apps/desktop/src
  seq 1001 >apps/desktop/src/new.rs
  run scripts/check-file-size.sh
  assert_eq "$status" 1
  assert_contains "$out" "apps/desktop/src/new.rs: 1001 lines"
}

test_passes_on_an_allowlisted_file_at_its_count() {
  file_size_repo "1200 crates/core/src/big.rs"
  write_lines 1200 crates/core/src/big.rs
  run scripts/check-file-size.sh
  assert_eq "$status" 0
}

test_fails_on_an_allowlisted_file_that_grew() {
  file_size_repo "1200 crates/core/src/big.rs"
  write_lines 1201 crates/core/src/big.rs
  run scripts/check-file-size.sh
  assert_eq "$status" 1
  assert_contains "$out" "crates/core/src/big.rs: 1201 lines, over its allowlisted 1200"
}

test_notes_an_allowlisted_file_that_shrank() {
  file_size_repo "1200 crates/core/src/big.rs"
  write_lines 1100 crates/core/src/big.rs
  run scripts/check-file-size.sh
  assert_eq "$status" 0
  assert_contains "$out" "note: crates/core/src/big.rs shrank to 1100 lines"
}
