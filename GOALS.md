# GammaLocal goals

Build a local-first, polished alternative for creating, editing, presenting, publishing, and exporting visual documents. This is an independent implementation; it does not claim feature parity with Gamma.app.

## Product goals

- [x] Create presentations, documents, and webpage-style documents from a prompt, an outline, a template, or imported content.
- [x] Keep all authoring data and AI inference local by default; use the installed llama.cpp runtime and provide clear setup/configuration instructions.
- [x] Ship a native Rust desktop app (egui/eframe) sharing the same engine, database, exports and local AI as the web server.
- [x] Offer a responsive card-based editor with autosave, card/block editing, reordering, duplication, deletion, and keyboard shortcuts.
- [x] Support useful content blocks: headings, paragraphs, lists, quotes, callouts, stats, code, images, dividers, and speaker notes.
- [x] Provide themes, layout choices, present mode, and accessible standalone share pages.
- [x] Include local AI actions for outlining, drafting, rewriting, continuing, document Q&A, and optional visual generation.
- [x] Import Markdown, text, HTML, PDF, DOCX, PPTX, and safely fetched public web pages.
- [x] Export editable PPTX and DOCX, PDF, Markdown, HTML, and the native JSON document format.
- [x] Provide templates, search, trash/restore, share links, and privacy-conscious view analytics.
- [x] Handle missing models/tools, malformed model output, interrupted generation, invalid files, and storage errors gracefully.
- [x] Keep the default server bind local-only; validate URL imports against SSRF and sanitize model-generated SVG.
- [x] Document installation, model setup, configuration, limitations, and verification steps.

## Engineering and quality gates

- [x] Build and run reliably on the target Linux system with the local llama.cpp setup.
- [x] Verify generation with the configured local model and check latency/memory on the 4 GB GPU.
- [x] Add automated tests for document parsing, SSRF blocking, and SVG sanitization.
- [x] Validate generated PPTX/DOCX/PDF files by reopening them with independent readers.
- [ ] Run a complete third-party security audit and fix findings before describing the app as production-ready.
- [x] Exercise the UI end to end in a browser at desktop size.
- [x] Verify the editor at mobile size and complete remaining editor shortcuts/undo/redo.

## Current status

- [x] Create the `samarth19-max/Gamma` repository checkout and push the initial scaffold.
- [x] Finish the UI and connect the complete editing and generation workflows.
- [x] Resolve all build errors and run tests.
- [x] Verify local inference, imports, exports, sharing, and security behavior.

## Verification evidence

- `cargo build`: succeeds with warnings only (web server + native desktop app).
- Native app: `./target/debug/gammalocal-app --selftest` passes 15 UI checks; with `GAMMA_SELFTEST_LLM=1` it also verifies live local-LLM outline and card generation (20 checks).
- `cargo test`: 7/7 unit tests pass.
- Local model: Qwen2.5-3B-Instruct Q4_K_M on CUDA; outline (~3 cards) ~8–10s; streamed cards ~10–20s each.
- API E2E: 20/20 checks passed (CRUD, SSE generation, all 6 export formats, all 4 import formats, share, analytics, SSRF blocks, search).
- Browser E2E: dashboard, create wizard, outline review, streamed card generation with visuals, card editor, undo/redo shortcuts, theme switching, present mode, export and share panels all exercised successfully.
- Desktop E2E: native dashboard, create/import wizard, outline review, card editor, themes, present mode, AI chat, export/share/analytics panels; desktop installer + launcher provided.
- Vendored `adobe-cmap-parser` regression tests pass for truncated/well-formed CMaps.

This checklist is a working target, not a statement that unchecked features are implemented or verified.
