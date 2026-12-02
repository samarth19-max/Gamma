# Vendored dependencies

## adobe-cmap-parser 0.4.1

- Upstream: <https://crates.io/crates/adobe-cmap-parser/0.4.1> (MIT).
- Why vendored: `get_unicode_map` and `get_byte_mapping` index their token vector
  with `i-1`, `i+1` and `i+2` without bounds checks. CMap streams produced by
  several PDF writers (including GammaLocal's own genpdf exporter) make the
  parser advance past the end of the token vector, which panics inside any
  process that imports the PDF (e.g. pdf-extract 0.7–0.12).
- What changed: added bounds-checked token accessors, converted `expect`/panic
  paths to `Err(...)`, and added regression tests for truncated and well-formed
  CMaps. Public API and parser behavior are unchanged for well-formed input.
- This is a minimal, local security/robustness patch so GammaLocal's PDF import
  is resilient. It is not an upstream release.

All other dependencies are unmodified crates.io releases recorded in Cargo.lock.
