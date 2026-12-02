//! Native desktop UI modules for GammaLocal.

pub mod app;
pub mod state;
pub mod theme;
pub mod widgets;

pub use state::GammaApp;

#[cfg(not(target_arch = "wasm32"))]
pub mod selftest;