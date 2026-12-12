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

test_prune_removes_a_file_that_no_longer_exists() {
  file_size_repo "1200 crates/core/src/gone.rs" "1300 crates/core/src/kept.rs"
  write_lines 1300 crates/core/src/kept.rs
  run scripts/check-file-size.sh --prune
  assert_eq "$status" 0
  assert_eq "$(cat scripts/file-size-allowlist.txt)" "$(printf '%s\n' "# path and line count" "1300 crates/core/src/kept.rs")"
  assert_contains "$out" "crates/core/src/gone.rs"
}

test_prune_removes_a_file_now_at_or_under_the_limit() {
  file_size_repo "1200 crates/core/src/at.rs" "1200 crates/core/src/under.rs" "1300 crates/core/src/kept.rs"
  write_lines 1000 crates/core/src/at.rs
  write_lines 400 crates/core/src/under.rs
  write_lines 1300 crates/core/src/kept.rs
  run scripts/check-file-size.sh --prune
  assert_eq "$status" 0
  assert_eq "$(cat scripts/file-size-allowlist.txt)" "$(printf '%s\n' "# path and line count" "1300 crates/core/src/kept.rs")"
  assert_contains "$out" "removed crates/core/src/at.rs: 1000 lines, at or under the limit"
}

test_prune_lowers_the_count_of_a_file_that_shrank_but_is_still_over() {
  file_size_repo "1200 apps/desktop/src/a.rs" "1300 crates/core/src/b.rs"
  write_lines 1100 apps/desktop/src/a.rs
  write_lines 1300 crates/core/src/b.rs
  run scripts/check-file-size.sh --prune
  assert_eq "$status" 0
  assert_eq "$(cat scripts/file-size-allowlist.txt)" "$(printf '%s\n' "# path and line count" "1100 apps/desktop/src/a.rs" "1300 crates/core/src/b.rs")"
  assert_contains "$out" "lowered apps/desktop/src/a.rs: 1200 to 1100 lines"
  run scripts/check-file-size.sh
  assert_eq "$status" 0
  assert_eq "$out" "ok: no .rs file over 1000 lines or past its allowlisted count"
}

test_prune_leaves_an_unchanged_allowlist_as_it_was() {
  file_size_repo "1200 apps/desktop/src/a.rs" "1300 crates/core/src/b.rs"
  write_lines 1200 apps/desktop/src/a.rs
  write_lines 1300 crates/core/src/b.rs
  before="$(cat scripts/file-size-allowlist.txt)"
  run scripts/check-file-size.sh --prune
  assert_eq "$status" 0
  assert_eq "$(cat scripts/file-size-allowlist.txt)" "$before"
}

test_prune_does_not_raise_the_count_of_a_file_that_grew() {
  file_size_repo "1200 crates/core/src/big.rs"
  write_lines 1250 crates/core/src/big.rs
  run scripts/check-file-size.sh --prune
  assert_eq "$status" 0
  assert_contains "$out" "kept crates/core/src/big.rs at 1200"
  assert_eq "$(cat scripts/file-size-allowlist.txt)" "$(printf '%s\n' "# path and line count" "1200 crates/core/src/big.rs")"
  run scripts/check-file-size.sh
  assert_eq "$status" 1
}

test_prune_removes_a_file_git_ignores() {
  file_size_repo "1200 crates/core/src/ignored.rs"
  mkdir -p crates/core/src
  seq 1200 >crates/core/src/ignored.rs
  echo "ignored.rs" >.gitignore
  run scripts/check-file-size.sh --prune
  assert_eq "$(cat scripts/file-size-allowlist.txt)" "# path and line count"
}

test_rejects_an_unknown_argument() {
  file_size_repo
  run scripts/check-file-size.sh --bogus
  assert_eq "$status" 2
  assert_contains "$err" "usage:"
}
