#!/usr/bin/env bash
# Collects the "Agent run" sections (#1034) of the last merged PRs into one table with medians,
# so changes to the agent setup (#1015) can be checked against numbers.
#
#   scripts/agent-run-report.sh [--limit N]
#
# --limit N   how many of the most recently merged PRs to read. Default: 40.
#
# Reads two formats: the table `scripts/agent-run-stats.sh` writes (its fix-rounds row was once
# labelled "`code-review` fix rounds", and PRs from before #1120 have no Reviews row, shown as `-`)
# and the one the cloud bot's workflow writes, marked "(bot)": it has no subagent, review or
# fix-round rows, and its tokens are the result message's input, cache-read and output totals.
# PRs with no section, with a section that holds no numbers (a subagent that had no transcript) or
# with a table this script can't read are listed by number after the table.
# Needs `gh` and `jq`.
set -euo pipefail

usage() {
  sed -n '2,15p' "$0" >&2
  exit 2
}

limit=40
while [ $# -gt 0 ]; do
  case "$1" in
    --limit)
      [ $# -ge 2 ] || usage
      limit="$2"
      shift 2
      ;;
    *) usage ;;
  esac
done
[[ "$limit" =~ ^[1-9][0-9]*$ ]] || usage

for tool in gh jq; do
  command -v "$tool" > /dev/null || {
    echo "agent-run-report.sh needs $tool" >&2
    exit 2
  }
done

gh pr list --state merged --limit "$limit" --json number,title,mergedAt,body | jq -r '
  # The lines under an "Agent run" heading, up to the next heading; null if there is none.
  def section:
    (. // "" | gsub("\r"; "") | split("\n")) as $lines
    | ($lines | map(test("^#+ *Agent run *$"; "i")) | index(true)) as $start
    | if $start == null then null
      else $lines[$start + 1:]
        | (map(test("^#+ ")) | index(true)) as $end
        | if $end == null then . else .[:$end] end
      end;
  # Table rows as {label: value}, dropping the header and separator rows.
  def rows:
    map(select(test("^\\|.*\\|")) | capture("^\\| *(?<k>[^|]*?) *\\| *(?<v>[^|]*?) *\\|"))
    | map(select(.k != "" and (.k | test("^-+$") | not)))
    | map({ key: (.k | ascii_downcase | gsub("`"; "")), value: .v }) | from_entries;
  def int: if . == null then null else (gsub(","; "") | tonumber? // null) end;
  def minutes:
    if . == null then null
    elif test("^[0-9]+ h [0-9]+ min$") then (capture("^(?<h>[0-9]+) h (?<m>[0-9]+) min$") | (.h | tonumber) * 60 + (.m | tonumber))
    elif test("^[0-9]+ min$") then (capture("^(?<m>[0-9]+)") | .m | tonumber)
    else null end;
  # A row that is there but whose value does not parse; "n/a" and "not counted" are left blank on purpose.
  def unreadable($v; parse): $v != null and ($v | test("^(n/a|not counted)$") | not) and ($v | parse) == null;
  def run($r):
    ($r["fix rounds"] // $r["code-review fix rounds"]) as $fix
    | if $r["tokens (main session)"] != null then
      { bot: false,
        turns: ($r["turns (model responses)"] | int),
        subagents: ($r["subagent calls"] | int),
        reviews: ($r["reviews (code-review runs)"] | int),
        fix: ($fix | int),
        wall: ($r["wall time"] | minutes),
        tokens: ($r["tokens (main session)"] | int),
        unreadable: (unreadable($r["subagent calls"]; int) or unreadable($r["reviews (code-review runs)"]; int)
          or unreadable($fix; int)
          or unreadable($r["wall time"]; minutes) or unreadable($r["tokens (main session)"]; int)) }
    elif $r["tokens (output)"] != null then
      [$r["tokens (input, not cached)"], $r["tokens (cache reads)"], $r["tokens (output)"]] as $tokens
      | { bot: true,
        turns: ($r["turns (model responses)"] | int),
        subagents: null, reviews: null, fix: null,
        wall: ($r["wall time"] | minutes),
        tokens: ($tokens | map(int) | if any(. == null) then null else add end),
        unreadable: (unreadable($r["wall time"]; minutes) or any($tokens[]; unreadable(.; int))) }
    else null end;
  def median:
    map(select(. != null)) | sort | length as $n
    | if $n == 0 then null
      elif $n % 2 == 1 then .[$n / 2 | floor]
      else (.[$n / 2 - 1] + .[$n / 2]) / 2 | round end;
  def thousands: tostring | until(test("^[0-9]{4}") | not; sub("(?<a>[0-9])(?<b>[0-9]{3})(?<c>,|$)"; "\(.a),\(.b)\(.c)"));
  def show: if . == null then "-" else tostring end;
  def hours: if . == null then "-" else "\(. / 60 | floor) h \(. % 60) min" end;
  def tok: if . == null then "-" else thousands end;

  map(. as $pr | (.body | section) as $s
    | if $s == null then { number, status: "none" }
      else ($s | rows) as $r
        | if ($r | length) == 0 then { number, status: "empty" }
          else (run($r)) as $run
            | if $run == null or $run.turns == null or $run.unreadable then { number, status: "unparsed" }
              else $run + { number, status: "ok", merged: ($pr.mergedAt[:10]) } end
          end
      end) as $all
  | [ $all[] | select(.status == "ok") ] as $ok
  | def numbers($status): [ $all[] | select(.status == $status) | "#\(.number)" ] | join(" ");
    "Agent run numbers from the last \($all | length) merged PRs: \($ok | length) with numbers.",
    "",
    "| PR | Merged | Turns | Subagent calls | Reviews | Fix rounds | Wall time | Tokens |",
    "| --- | --- | --- | --- | --- | --- | --- | --- |",
    ( $ok[] | "| #\(.number)\(if .bot then " (bot)" else "" end) | \(.merged) | \(.turns | show) | \(.subagents | show) | \(.reviews | show) | \(.fix | show) | \(.wall | hours) | \(.tokens | tok) |" ),
    "| **Median** | | \([ $ok[].turns ] | median | show) | \([ $ok[].subagents ] | median | show) | \([ $ok[].reviews ] | median | show) | \([ $ok[].fix ] | median | show) | \([ $ok[].wall ] | median | hours) | \([ $ok[].tokens ] | median | tok) |",
    "",
    ( if any($ok[]; .bot) then "Bot tokens leave out cache writes, so the token median mixes two measures; compare it loosely.", "" else empty end ),
    ( if numbers("unparsed") != "" then "Agent run section this script could not read: \(numbers("unparsed"))" else empty end ),
    ( if numbers("empty") != "" then "Agent run section with no numbers: \(numbers("empty"))" else empty end ),
    ( if numbers("none") != "" then "No Agent run section: \(numbers("none"))" else empty end )
'
