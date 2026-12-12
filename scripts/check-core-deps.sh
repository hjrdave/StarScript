#!/usr/bin/env bash
# Fails if crates/core depends, directly or transitively, on egui or wgpu (ADR 0001), or if
# crates/session depends on egui, wgpu or the StarScript render, fonts or desktop crates
# (ADR 0029). crates/session's tests may use the renderer to export a PNG, but never egui, eframe
# or the desktop app (#1088), so its dev-dependencies are checked for those too.
set -euo pipefail

ui='egui|eframe|egui-[a-z-]+|egui_[a-z_]+|wgpu|wgpu-[a-z-]+'

# Prints the packages in $1's dependency tree that match the regex $2, following the edge kinds
# $3 (normal and build by default). Exits the script if `cargo tree` fails, so a broken manifest
# can't pass as "no offenders".
offenders() {
  local tree
  tree=$(cargo tree -p "$1" -e "${3:-normal,build}" --prefix none --format '{p}') || exit 1
  echo "$tree" | awk '{print $1}' | sort -u | grep -E "$2" || true
}

status=0

core=$(offenders starscript-core "^($ui)$")
if [[ -n "$core" ]]; then
  echo "error: starscript-core must not depend on egui or wgpu, but it pulls in:" >&2
  echo "$core" | sed 's/^/  /' >&2
  status=1
fi

session=$(offenders starscript-session "^($ui|starscript-render|starscript-fonts|starscript-desktop)$")
if [[ -n "$session" ]]; then
  echo "error: starscript-session must not depend on egui, wgpu or the render, fonts or desktop crates, but it pulls in:" >&2
  echo "$session" | sed 's/^/  /' >&2
  status=1
fi

session_tests=$(offenders starscript-session "^(egui|eframe|egui-[a-z-]+|egui_[a-z_]+|starscript-desktop)$" normal,build,dev)
if [[ -n "$session_tests" ]]; then
  echo "error: starscript-session's tests must not depend on egui, eframe or the desktop crate, but they pull in:" >&2
  echo "$session_tests" | sed 's/^/  /' >&2
  status=1
fi

if [[ $status -ne 0 ]]; then exit 1; fi
echo "starscript-core has no egui or wgpu dependency; starscript-session has no UI, GPU or render dependency, and its tests none on egui or the desktop app."
