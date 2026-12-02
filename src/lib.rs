//! GammaLocal core library.
//!
//! The application ships two binaries on top of this library:
//! - `gammalocal`   — the local web server (http://127.0.0.1:8787)
//! - `gammalocal-app` — the native desktop app (egui)
//!
//! Sharing these modules keeps generation, storage, exports and share pages
//! identical between the browser UI and the desktop UI.

pub mod config;
pub mod db;
pub mod errors;
pub mod exec;
pub mod htmlpage;
pub mod llm;
pub mod markdown;
pub mod models;
pub mod office;
pub mod prompts;
pub mod ssrf;
pub mod svg_san;
pub mod themes;

pub use config::Config;
pub use db::Db;
pub use llm::LlamaServer;
pub use models::{Block, Card, Document, StatItem};
