//! Helpers for the `--selftest` headless UI check.

use crate::native::state::GammaApp;
use std::sync::Arc;

pub fn build_app() -> GammaApp {
    let tmp = std::env::temp_dir().join(format!(
        "gammalocal-selftest-{}-{}.db",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let mut cfg = gammalocal_lib::config::Config::load();
    cfg.db_path = tmp;
    let mut app = GammaApp::new_with(Arc::new(cfg), false);

    // Seed one document so the dashboard path is exercised.
    let doc = gammalocal_lib::models::Document {
        subtitle: "Seed subtitle".into(),
        cards: vec![],
        visual_style: "illustration".into(),
    };
    let _ = app.db.insert_doc(
        &uuid::Uuid::new_v4().to_string(),
        "Self-Test Deck",
        "presentation",
        "aurora",
        &doc,
        &serde_json::json!({"card_count": 0}),
    );
    app.refresh_docs();
    app
}

pub fn check(name: &str, ok: bool, app: &mut GammaApp) {
    if ok {
        println!("PASS {name}");
    } else {
        println!("FAIL {name}");
        app.selftest_failures.push(name.to_string());
    }
}
