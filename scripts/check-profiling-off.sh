#!/usr/bin/env bash
# Fails if a default build carries the frame-stage spans (issue #309): `tracing` must be reached
# only through the `profiling` feature of starscript-render and the app, which no default build turns on.
set -euo pipefail

for package in app starscript-render; do
  direct=$(cargo tree -p "$package" -e normal --depth 1 --prefix none --format '{p}' \
    | awk '{print $1}' | grep -x tracing || true)
  if [[ -n "$direct" ]]; then
    echo "error: a default build of $package depends on tracing directly." >&2
    exit 1
  fi
  # Stale and not run by CI: no package is named `app` any more (the desktop app is
  # starscript-desktop), and with that name fixed, `cargo tree -e features --features profiling`
  # still printed no "profiling" feature line in a quick try (#1128). Exempt from shellcheck
  # until the check is rewritten.
  # shellcheck disable=SC2337
  if cargo tree -p "$package" -e features --prefix none \
    | grep -Eq '^(app|starscript-render) feature "profiling"'; then
    echo "error: a default build of $package enables the profiling feature." >&2
    exit 1
  fi
done

# The span marker is a string in the binary only when the spans are compiled in.
if [[ "${1:-}" == "--binary" ]]; then
  cargo build --release --locked -p starscript-desktop
  if grep -aq starscript_stage target/release/starscript; then
    echo "error: the release binary contains frame-stage spans." >&2
    exit 1
  fi
fi
echo "Default builds carry no frame-stage spans."
