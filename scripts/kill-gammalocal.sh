#!/usr/bin/env bash
# GammaLocal Kill Switch
#
# Stops GammaLocal desktop app, web server, and the llama-server instance that
# GammaLocal started. It deliberately does NOT touch other GPU/AI processes
# (e.g. GTA tooling, ollama, other llama-server instances).
#
# Safe to run any time; prints exactly what it stopped.
set -uo pipefail

stopped=0

say() {
  printf '%s\n' "$*"
  if command -v notify-send >/dev/null 2>&1; then
    notify-send -a "GammaLocal" "GammaLocal Kill Switch" "$*" 2>/dev/null || true
  fi
}

kill_pids() {
  local label="$1"; shift
  local pids=("$@")
  if (( ${#pids[@]} == 0 )); then
    return
  fi
  echo "Stopping $label: ${pids[*]}"
  kill "${pids[@]}" 2>/dev/null || true
  stopped=$((stopped + ${#pids[@]}))
}

# 1. GammaLocal GUI and web server binaries
mapfile -t app_pids < <(pgrep -f '(^|/)gammalocal(-app)?( |$)' 2>/dev/null || true)
# Filter to actual GammaLocal binaries only (avoid matching this script's text).
mapfile -t app_pids < <(printf '%s\n' "${app_pids[@]}" | while read -r pid; do
  [[ -z "$pid" ]] && continue
  exe=$(readlink -f "/proc/$pid/exe" 2>/dev/null || true)
  case "$exe" in
    */gammalocal|*/gammalocal-app) echo "$pid" ;;
  esac
done)
kill_pids "GammaLocal app" "${app_pids[@]}"

# 2. llama-server instances that GammaLocal started.
#    Identification: command line includes our model directory AND our port 8801.
mapfile -t llama_pids < <(pgrep -f 'llama-server' 2>/dev/null || true)
mapfile -t llama_pids < <(printf '%s\n' "${llama_pids[@]}" | while read -r pid; do
  [[ -z "$pid" ]] && continue
  cmd=$(tr '\0' ' ' < "/proc/$pid/cmdline" 2>/dev/null || true)
  case "$cmd" in
    *"Downloads/gamma/models"*|*"GAMMA_LLAMA_PORT=8801"*|*"--port 8801"*) echo "$pid" ;;
  esac
done)
kill_pids "GammaLocal llama-server" "${llama_pids[@]}"

# 3. Give processes a moment, then force-kill survivors.
sleep 1
remaining=()
for pid in "${app_pids[@]}" "${llama_pids[@]}"; do
  [[ -z "$pid" ]] && continue
  if kill -0 "$pid" 2>/dev/null; then
    remaining+=("$pid")
  fi
done
if (( ${#remaining[@]} > 0 )); then
  echo "Force-stopping: ${remaining[*]}"
  kill -9 "${remaining[@]}" 2>/dev/null || true
fi

if (( stopped == 0 )); then
  say "GammaLocal is not running — nothing to stop."
else
  say "Stopped GammaLocal ($stopped process(es))."
fi
