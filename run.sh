#!/usr/bin/env bash
# Run GammaLocal (dev profile by default, release with --release).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

export GAMMA_ROOT="${GAMMA_ROOT:-$(pwd)}"
export GAMMA_PORT="${GAMMA_PORT:-8787}"

PROFILE="debug"
if [[ "${1:-}" == "--release" ]]; then
  PROFILE="release"
fi

BIN="target/$PROFILE/gammalocal"
if [[ ! -x "$BIN" ]]; then
  echo "Building ($PROFILE)…"
  if [[ "$PROFILE" == "release" ]]; then
    cargo build --release
  else
    cargo build
  fi
fi

exec "$BIN"
