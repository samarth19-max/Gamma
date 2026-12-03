# GammaLocal

**AI presentations, documents & webpages — generated and edited 100% on your machine.**

A local-first alternative to Gamma.app, built as a native Rust desktop app with
a local web companion for share links. It uses your own llama.cpp runtime and a
GGUF model; no API keys, no cloud calls, and no data leaves your computer.

> Independent clean-room implementation. Not affiliated with Gamma.app.

## What's in the box

- **Native desktop app** — a real egui window with a Gamma-style workspace
  sidebar, template gallery, create wizard, card editor, present mode and AI
  agent panel. No browser required.
- **Three formats** — 16:9 presentations, flowing documents, and webpage-style
  pages. Same card model, different rendering, like Gamma.
- **AI generation** — prompt → outline (reviewable/editable) → full cards with
  streaming text and optional AI SVG illustrations.
- **Continue half-baked drafts** — open an unfinished document and pick
  "Continue this draft": the AI proposes new cards that build on your existing
  content without repeating it. The original cards are preserved.
- **Card editor** — 10 block types (headings, paragraphs, bullets, numbered
  lists, quotes, code, callouts, stats, images, dividers), card layouts, theme
  switcher, autosave, undo/redo, per-card and per-block AI actions (rewrite,
  expand, shorten, bulletize, continue, chat).
- **9 themes** — including a warm editorial theme, applied identically in
  editor, present mode, published pages, and exports.
- **Present mode** — keyboard-navigable 16:9 slideshow.
- **Publish** — share links to a themed standalone page; view/unique-visitor
  analytics with a daily sparkline (privacy-preserving: hashed visitor IDs,
  never raw IPs).
- **Import** — Markdown, TXT, HTML, DOCX, PPTX, PDF (with OCR-less text
  extraction), and public URLs with SSRF protection.
- **Export** — PPTX, DOCX, PDF, HTML, Markdown, JSON. All exporters are native
  Rust (OOXML writers + genpdf); no Office install required.
- **Templates** — 6 starters: pitch deck, quarterly report, how-to guide,
  landing page, lecture notes, listicle.
- **Kill switch** — a desktop icon that stops the GammaLocal app, its web
  server and its own llama-server, without touching other GPU workloads.

## Quick start

```bash
# 1. Download a local model (≈2 GB, tuned for a 4 GB GPU)
./scripts/setup.sh

# 2a. Native desktop app
./run-app.sh --release

# 2b. Or run the web UI / share server
./run.sh --release            # http://127.0.0.1:8787

# Optional: install the desktop app in your application menu
./install-desktop.sh
```

The desktop app and web server share the same database and AI engine, so you
can create in the app and publish links through the server.

The server binds to `127.0.0.1` by default. Keep it that way unless you know
what you're doing; the app has no authentication.

### Kill switch

The **Stop GammaLocal** desktop icon (installed by `install-desktop.sh`) runs
`scripts/kill-gammalocal.sh`. It stops only GammaLocal processes:

- `gammalocal-app` (desktop UI)
- `gammalocal` (web server)
- the `llama-server` that GammaLocal started with its own model path/port

It deliberately leaves other GPU jobs and other llama-server instances alone,
so it's safe to use while other AI workloads are running.

## Requirements

- Rust 1.80+ (2021 edition)
- A llama.cpp build providing `llama-server` (CUDA build recommended)
- A GGUF instruct model (default: Qwen2.5-3B-Instruct Q4_K_M)
- DejaVu fonts for PDF export (`fonts-dejavu-core` on Debian/Ubuntu)
- For the desktop app: a Wayland or X11 session (egui; no webview libraries)

## Configuration

Everything is configurable via environment variables; defaults fit a local
development machine.

| Variable | Default | Purpose |
|----------|---------|---------|
| `GAMMA_ROOT` | crate dir | Project root |
| `GAMMA_PORT` | `8787` | Web UI port |
| `GAMMA_BIND` | `127.0.0.1` | Bind address |
| `GAMMA_MODEL` | `../models/qwen2.5-3b-instruct-q4_k_m.gguf` | GGUF model |
| `GAMMA_LLAMA_BIN` | `/home/.../llama-server` | llama.cpp binary |
| `GAMMA_LLAMA_PORT` | `8801` | llama-server port |
| `GAMMA_NGL` | `999` | GPU layers to offload |
| `GAMMA_CTX` | `8192` | Context window |
| `GAMMA_DB` | `./data/gamma.db` | SQLite database |
| `GAMMA_EXPORT_DIR` | `$TMP/gammalocal-exports` | Export scratch dir |
| `GAMMA_MAX_IMPORT_MB` | `25` | Max upload size |

If a healthy llama-server already listens on `GAMMA_LLAMA_PORT`, GammaLocal
reuses it; otherwise it spawns one from `GAMMA_LLAMA_BIN` and kills it on
shutdown. `GAMMA_NGL=999` offloads everything that fits; the 3B Q4_K_M model
fits fully in a 4 GB GPU and generates at roughly 35–45 tokens/sec there.
If the GPU is busy (for example another AI job is using VRAM), GammaLocal
automatically retries with CPU-only inference rather than failing.

## Architecture

| Module | Purpose |
|--------|---------|
| `src/main.rs` | Web server binary |
| `src/bin/desktop.rs` | Native desktop app (egui) |
| `src/bin/native/` | Native UI: dashboard, editor, panels, modals |
| `src/lib.rs` | Shared core library |
| `src/config.rs` | Env-driven configuration |
| `src/llm.rs` | llama-server supervision + streaming client |
| `src/prompts.rs` | Prompt library tuned for small instruct models |
| `src/models.rs` | Card/block document model |
| `src/markdown.rs` | Markdown parser (block + inline) |
| `src/db.rs` | SQLite persistence (rusqlite, WAL) |
| `src/office/` | Native OOXML writers/readers + genpdf PDF export |
| `src/htmlpage.rs` | Shared themed HTML renderer |
| `src/ssrf.rs` | SSRF-safe URL fetching for web import |
| `src/svg_san.rs` | Whitelist SVG sanitizer for AI visuals |
| `src/routes/` | HTTP API, SSE streams, share pages |
| `ui/` | Vanilla JS SPA (no build step) |

## Security notes

- Loopback bind by default; no authentication is provided.
- URL import: http/https only, DNS resolved and pinned to a public IP, private
  / loopback / link-local / CGNAT / reserved ranges rejected on every redirect.
- AI-generated SVG is rebuilt from a strict element/attribute whitelist before
  it is stored or served.
- AI requests are serialized (`Semaphore(1)`) so a small GPU doesn't thrash.
- All SQL uses parameterized statements. No shell subprocesses.

## Tests

```bash
cargo test                                      # unit tests (markdown, SSRF, SVG)
cargo test --manifest-path vendor/adobe-cmap-parser/Cargo.toml  # vendored parser
./target/debug/gammalocal-app --selftest        # native UI state checks
GAMMA_SELFTEST_LLM=1 ./target/debug/gammalocal-app --selftest   # + live local LLM
./scripts/smoke.sh http://127.0.0.1:8787         # end-to-end smoke tests
```

The native selftest covers UI state transitions, exports, share, analytics,
and the half-baked-document continuation flow. With `GAMMA_SELFTEST_LLM=1` it
also verifies local-LLM outline generation and card generation.

The smoke suite covers document CRUD, all six export formats, all import
formats, share pages, analytics and SSRF blocking. Browser-level behavior was
verified for the dashboard, AI generation wizard, outline review, card editor,
undo/redo shortcuts, theme switching, present mode, and export/share panels.

## License

MIT. Vendored `adobe-cmap-parser` is also MIT (see `vendor/README.md`).
