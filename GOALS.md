# GammaLocal goals

Build a local-first, polished alternative for creating, editing, presenting, publishing, and exporting visual documents. This is an independent implementation; it does not claim feature parity with Gamma.app.

## Product goals

- [ ] Create presentations, documents, and webpage-style documents from a prompt, an outline, a template, or imported content.
- [ ] Keep all authoring data and AI inference local by default; use the installed llama.cpp runtime and provide clear setup/configuration instructions.
- [ ] Offer a responsive card-based editor with autosave, card/block editing, reordering, duplication, deletion, undo/redo, and keyboard shortcuts.
- [ ] Support useful content blocks: headings, paragraphs, lists, quotes, callouts, stats, code, images, dividers, and speaker notes.
- [ ] Provide themes, layout choices, present mode, and accessible standalone share pages.
- [ ] Include local AI actions for outlining, drafting, rewriting, continuing, document Q&A, and optional visual generation.
- [ ] Import Markdown, text, HTML, PDF, DOCX, PPTX, and safely fetched public web pages.
- [ ] Export editable PPTX and DOCX, PDF, Markdown, HTML, and the native JSON document format.
- [ ] Provide templates, search, trash/restore, share links, and privacy-conscious view analytics.
- [ ] Handle missing models/tools, malformed model output, interrupted generation, invalid files, and storage errors gracefully.
- [ ] Keep the default server bind local-only; validate URL imports against SSRF and sanitize model-generated SVG.
- [ ] Document installation, model setup, configuration, limitations, and verification steps.

## Engineering and quality gates

- [ ] Build and run reliably on the target Linux system with the local llama.cpp setup.
- [ ] Verify generation with the configured local model and check latency/memory on the 4 GB GPU.
- [ ] Add automated tests for document CRUD, generation parsing, imports/exports, SSRF blocking, and SVG sanitization.
- [ ] Validate generated PPTX/DOCX/PDF files by reopening them with independent readers.
- [ ] Run a complete security review and fix findings before describing the app as production-ready.
- [ ] Exercise the UI end to end in a browser at desktop and mobile sizes.

## Current status

- [x] Create the `samarth19-max/Gamma` repository checkout and push the initial scaffold.
- [ ] Finish the UI and connect the complete editing and generation workflows.
- [ ] Resolve all build errors and run tests.
- [ ] Verify local inference, imports, exports, sharing, and security behavior.

This checklist is a working target, not a statement that unchecked features are implemented or verified.
