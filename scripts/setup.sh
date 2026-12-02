#!/usr/bin/env bash
# GammaLocal setup: download a local model sized for a 4 GB GPU.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MODEL_DIR="$ROOT/../models"
mkdir -p "$MODEL_DIR"

MODEL_URL="${GAMMA_MODEL_URL:-https://huggingface.co/Qwen/Qwen2.5-3B-Instruct-GGUF/resolve/main/qwen2.5-3b-instruct-q4_k_m.gguf}"
MODEL_FILE="$MODEL_DIR/qwen2.5-3b-instruct-q4_k_m.gguf"

if [[ -f "$MODEL_FILE" ]]; then
  echo "Model already present: $MODEL_FILE"
else
  echo "Downloading Qwen2.5-3B-Instruct Q4_K_M (~2 GB)…"
  curl -L --fail --progress-bar -o "$MODEL_FILE" "$MODEL_URL"
fi

LLAMA_BIN="${GAMMA_LLAMA_BIN:-/home/samarth/prism-llama/build/bin/llama-server}"
if [[ ! -x "$LLAMA_BIN" ]]; then
  echo
  echo "NOTE: llama-server not found at: $LLAMA_BIN"
  echo "Set GAMMA_LLAMA_BIN to your llama.cpp build's llama-server binary."
  echo "Build from source with CUDA:"
  echo "  git clone https://github.com/ggml-org/llama.cpp"
  echo "  cmake -B build -DGGML_CUDA=ON && cmake --build build --config Release -j"
else
  echo "llama-server: $LLAMA_BIN"
fi

FONT_DIR="/usr/share/fonts/truetype/dejavu"
if [[ ! -f "$FONT_DIR/DejaVuSans.ttf" ]]; then
  echo
  echo "NOTE: DejaVu fonts not found. PDF export needs them:"
  echo "  sudo apt-get install fonts-dejavu-core"
fi

echo
echo "Setup complete. Run:  cargo run --release"
