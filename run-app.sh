#!/usr/bin/env bash
# Launch the GammaLocal native desktop app.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

export GAMMA_ROOT="${GAMMA_ROOT:-$(pwd)}"

PROFILE="debug"
if [[ "${1:-}" == "--release" ]]; then
  PROFILE="release"
fi

BIN="target/$PROFILE/gammalocal-app"
if [[ ! -x "$BIN" ]]; then
  echo "Building GammaLocal desktop app ($PROFILE)…"
  if [[ "$PROFILE" == "release" ]]; then
    cargo build --release --bin gammalocal-app
  else
    cargo build --bin gammalocal-app
  fi
fi

exec "$BIN" "$@"
