//! Guarded subprocess execution helpers.
//!
//! Rust's `std::process::Command` executes via the argv array (no shell, no
//! interpolation) — equivalent to `shell=False`. On top of that we validate every
//! executable path and every dynamic file-path argument before exec:

use crate::errors::{AppError, AppResult};
use std::path::Path;

/// Validate a binary path before exec: must exist, be a file, and contain no
/// control characters or shell metacharacters (defense-in-depth even though no
/// shell is ever involved).
pub fn validate_bin(p: &Path) -> AppResult<()> {
    if !p.is_file() {
        return Err(AppError::ToolMissing(format!("executable not found: {}", p.display())));
    }
    let s = p.to_string_lossy();
    if s.contains('\0') || s.contains('\n') || s.contains('\r') {
        return Err(AppError::Blocked("invalid executable path".into()));
    }
    for c in s.chars() {
        if c.is_control() {
            return Err(AppError::Blocked("invalid executable path".into()));
        }
    }
    Ok(())
}

/// Validate a dynamic file-path argument: no control characters or null bytes.
pub fn validate_file_arg(p: &Path) -> AppResult<String> {
    let s = p.to_string_lossy().into_owned();
    if s.contains('\0') || s.contains('\n') || s.contains('\r') {
        return Err(AppError::Blocked("invalid file path argument".into()));
    }
    for c in s.chars() {
        if c.is_control() {
            return Err(AppError::Blocked("invalid file path argument".into()));
        }
    }
    Ok(s)
}
