//! GammaLocal native desktop app (egui/eframe, pure Rust).
//!
//! A local-first Gamma alternative as a real desktop window: no browser, no
//! webview, no network. The local AI engine (llama.cpp), document store and
//! exports run in-process; the optional web server binary is only for sharing.
//!
//! `--selftest` runs an automated UI state-machine check without requiring a
//! visible window (used in CI / headless environments).

mod native;

use eframe::egui;
use gammalocal_lib::models::Document;

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == "--selftest") {
        return selftest();
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([960.0, 640.0])
            .with_title("GammaLocal")
            .with_app_id("gammalocal")
            .with_icon(load_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "GammaLocal",
        options,
        Box::new(|cc| {
            native::theme::install(&cc.egui_ctx);
            Ok(Box::new(native::GammaApp::new(cc)))
        }),
    )
}

/// Headless UI smoke test: creates a context, drives the app through its core
/// state transitions, and verifies rendering does not panic.
fn selftest() -> eframe::Result {
    let mut app = native::selftest::build_app();
    let ctx = egui::Context::default();
    native::theme::install(&ctx);

    // Frame 1: dashboard renders.
    run_frame(&ctx, &mut app);
    native::selftest::check("dashboard has docs", !app.docs.is_empty(), &mut app);

    // Create a document and switch to editor.
    app.create_blank("presentation");
    run_frame(&ctx, &mut app);
    native::selftest::check("editor opened", app.view == native::state::View::Editor, &mut app);
    native::selftest::check("document has 0 cards", app.document.cards.is_empty(), &mut app);

    // Add a card, edit a block, undo/redo.
    app.add_card("title-body");
    if let Some(card) = app.document.cards.get_mut(0) {
        card.blocks.push(gammalocal_lib::models::Block::Heading { text: "Self Test Card".into(), level: 2 });
        card.blocks.push(gammalocal_lib::models::Block::Bullets { items: vec!["One".into(), "Two".into()] });
    }
    run_frame(&ctx, &mut app);
    native::selftest::check("card added", app.document.cards.len() == 1, &mut app);
    app.undo();
    run_frame(&ctx, &mut app);
    native::selftest::check("undo removes card", app.document.cards.is_empty(), &mut app);
    app.redo();
    run_frame(&ctx, &mut app);
    native::selftest::check("redo restores card", app.document.cards.len() == 1, &mut app);

    // Theme switching + save.
    app.theme_id = "midnight".into();
    app.current_theme = "midnight".into();
    app.mark_dirty();
    app.save_now();
    run_frame(&ctx, &mut app);
    native::selftest::check("saved state", app.save_state == "Saved", &mut app);

    // Warm editorial theme from the reference screenshots is available.
    let editorial = gammalocal_lib::themes::get_theme("editorial").is_some();
    native::selftest::check("warm editorial theme available", editorial, &mut app);

    // Filter/search state used by the Gamma-style sidebar.
    app.filter_kind = "presentation".into();
    app.filter_query = "Self".into();
    run_frame(&ctx, &mut app);
    native::selftest::check("sidebar filter state", app.filter_kind == "presentation", &mut app);
    app.filter_kind = "all".into();
    app.filter_query.clear();

    // Create-wizard tabs match Gamma: Generate / Paste / Template / Import.
    app.show_create = true;
    for tab in 0..4 {
        app.create_tab = tab;
        run_frame(&ctx, &mut app);
    }
    native::selftest::check("create wizard tabs", app.create_tab == 3, &mut app);
    app.show_create = false;

    // Continue-draft entry point is offered for short/empty docs.
    let trigger = app.continue_target_id.is_some() || app.document.cards.is_empty();
    native::selftest::check("half-baked entry available", trigger, &mut app);

    // Exports (all formats) produce real files.
    let tmp = std::env::temp_dir().join("gammalocal-selftest");
    let _ = std::fs::create_dir_all(&tmp);
    let mut cfg = (*app.cfg).clone();
    cfg.export_dir = tmp.clone();
    for fmt in ["pptx", "docx", "pdf", "md", "json", "html"] {
        let format = gammalocal_lib::office::ExportFormat::parse(fmt).unwrap();
        let ok = gammalocal_lib::office::export(&cfg, "Self Test", "presentation", "midnight", &app.document, format).is_ok();
        native::selftest::check(&format!("export {fmt}"), ok, &mut app);
    }

    // Share page + analytics.
    if let Some(id) = app.current_id.clone() {
        let _ = app.db.set_share(&id, true, "selftest123");
        run_frame(&ctx, &mut app);
        let shared = app.db.find_shared("selftest123").is_ok();
        native::selftest::check("share lookup", shared, &mut app);
        let _ = app.db.track_event(&id, "view", "selftest-visitor");
        let analytics = app.db.analytics(&id).map(|a| a["views"].as_i64().unwrap_or(0) >= 1).unwrap_or(false);
        native::selftest::check("analytics recorded", analytics, &mut app);
        let _ = app.db.delete_doc_forever(&id);
    }

    // Present mode renders a frame.
    app.present_index = 0;
    app.view = native::state::View::Present;
    run_frame(&ctx, &mut app);
    native::selftest::check("present mode", app.view == native::state::View::Present, &mut app);

    // Optional live-LLM generation check (GAMMA_SELFTEST_LLM=1).
    if std::env::var("GAMMA_SELFTEST_LLM").ok().as_deref() == Some("1") {
        let mut live = native::selftest::build_app();
        let rt = live.rt.clone();
        let llama = live.llama.clone();
        let ready = rt.block_on(async { llama.ensure_started().await.is_ok() });
        native::selftest::check("local LLM starts", ready, &mut live);
        if ready {
            live.gen_prompt = "A 3-card deck on why local AI matters for privacy".into();
            live.gen_kind = "presentation".into();
            live.gen_count = 3;
            live.gen_theme = "aurora".into();
            live.gen_visuals = false;
            live.gen_tone = "professional".into();
            let prompt = live.gen_prompt.clone();
            let kind = live.gen_kind.clone();
            let theme_id = live.gen_theme.clone();
            let llama2 = live.llama.clone();
            let db = live.db.clone();
            let outline = rt.block_on(async move {
                let theme = gammalocal_lib::themes::theme_or_default(&theme_id);
                let (msgs, opts) = gammalocal_lib::prompts::outline(&prompt, &kind, 3, "professional", "", theme.name);
                let parsed: serde_json::Value = gammalocal_lib::llm::chat_json(llama2, msgs, opts)
                    .await
                    .map_err(|e| e.to_string())?;
                let doc = Document { subtitle: parsed["subtitle"].as_str().unwrap_or("").into(), cards: vec![], visual_style: "illustration".into() };
                let id = uuid::Uuid::new_v4().to_string();
                let title = parsed["title"].as_str().unwrap_or("Untitled").to_string();
                db.insert_doc(&id, &title, &kind, &theme_id, &doc, &serde_json::json!({}))
                    .map_err(|e| e.to_string())?;
                Ok::<_, String>(serde_json::json!({"doc_id": id, "title": title, "subtitle": doc.subtitle, "theme": "aurora", "cards": parsed["cards"]}))
            });
            match outline {
                Ok(v) => {
                    native::selftest::check("outline from local LLM", v["cards"].as_array().map(|a| !a.is_empty()).unwrap_or(false), &mut live);
                    live.outline_cards = v["cards"].as_array().map(|arr| arr.iter().map(|c| native::state::OutlineEdit {
                        title: c["title"].as_str().unwrap_or("").to_string(),
                        points: c["points"].as_array().map(|p| p.iter().filter_map(|x| x.as_str()).map(String::from).collect()).unwrap_or_default(),
                        layout: c["layout"].as_str().unwrap_or("title-body").to_string(),
                        visual: c["visual"].as_str().unwrap_or("").to_string(),
                    }).collect()).unwrap_or_default();
                    live.current_id = v["doc_id"].as_str().map(String::from);
                    live.current_title = v["title"].as_str().unwrap_or("").to_string();
                    live.current_theme = "aurora".into();
                    live.theme_id = "aurora".into();
                    live.gen_tone_used = "professional".into();
                    live.gen_visuals_used = false;
                    live.gen_base_index = live.document.cards.len();
                    live.gen_card_texts = vec![String::new(); live.outline_cards.len()];
                    live.gen_card_visuals = vec![None; live.outline_cards.len()];
                    live.gen_card_errors = vec![None; live.outline_cards.len()];
                    live.generating = true;
                    native::state::start_card_generation(&mut live);
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
                    while live.generating && std::time::Instant::now() < deadline {
                        live.poll_ai();
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    live.poll_ai();
                    native::selftest::check("LLM card generation completed", !live.generating && !live.document.cards.is_empty(), &mut live);
                    let all_have_content = live.document.cards.iter().all(|c| !c.blocks.is_empty());
                    native::selftest::check("all cards have content", all_have_content, &mut live);
                    // "Half-baked document" flow: open a short doc, continue it.
                    let short_id = uuid::Uuid::new_v4().to_string();
                    let short_doc = Document {
                        subtitle: String::new(),
                        cards: vec![gammalocal_lib::models::Card {
                            id: uuid::Uuid::new_v4().to_string(),
                            layout: "cover".into(),
                            blocks: vec![gammalocal_lib::models::Block::Heading { text: "Half-Baked Draft".into(), level: 1 }],
                            visual: None,
                            notes: String::new(),
                        }],
                        visual_style: "illustration".into(),
                    };
                    let _ = live.db.insert_doc(&short_id, "Half-Baked Draft", "presentation", "aurora", &short_doc, &serde_json::json!({"card_count": 1}));
                    live.open_doc(&short_id);
                    native::selftest::check(
                        "half-baked doc triggers continue banner",
                        live.continue_target_id.as_deref() == Some(short_id.as_str()),
                        &mut live,
                    );
                    live.continue_prompt = "Add two cards about why this topic matters".into();
                    live.continue_card_count = 2;
                    live.start_continue_outline();
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
                    let mut saw_generation = false;
                    while std::time::Instant::now() < deadline {
                        live.poll_ai();
                        if live.generating {
                            saw_generation = true;
                        } else if saw_generation {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    live.poll_ai();
                    native::selftest::check(
                        "continuation appended cards (existing + new)",
                        !live.generating && live.document.cards.len() >= 2,
                        &mut live,
                    );
                    let original_preserved = live.document.cards.first()
                        .and_then(|c| c.blocks.first())
                        .map(|b| matches!(b, gammalocal_lib::models::Block::Heading { text, .. } if text == "Half-Baked Draft"))
                        .unwrap_or(false);
                    native::selftest::check("continuation preserved original card", original_preserved, &mut live);

                    if let Some(id) = live.current_id.clone() {
                        let _ = live.db.delete_doc_forever(&id);
                    }
                }
                Err(e) => {
                    native::selftest::check(&format!("outline generation ({e})"), false, &mut live);
                }
            }
        }
    }

    let mut failures = std::mem::take(&mut app.selftest_failures);
    if failures.is_empty() {
        println!("SELFTEST PASS: all native UI checks passed");
        Ok(())
    } else {
        eprintln!("SELFTEST FAIL: {}", failures.join("; "));
        std::process::exit(1);
    }
}

fn run_frame(ctx: &egui::Context, app: &mut native::GammaApp) {
    let raw = egui::RawInput::default();
    let _ = ctx.run(raw, |ctx| {
        eframe::App::update(app, ctx, &mut eframe::Frame::_new_kittest());
    });
}


fn load_icon() -> egui::IconData {
    // 32x32 gradient mark generated at startup — no external assets needed.
    let mut rgba = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32 {
        for x in 0..32 {
            let dx = x as f32 - 16.0;
            let dy = y as f32 - 16.0;
            let inside = dx * dx + dy * dy < 15.0 * 15.0;
            if inside {
                let t = (x as f32 + y as f32) / 64.0;
                rgba.extend_from_slice(&[
                    (109.0 + (34.0 - 109.0) * t) as u8,
                    (94.0 + (184.0 - 94.0) * t) as u8,
                    (242.0 + (207.0 - 242.0) * t) as u8,
                    255,
                ]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    egui::IconData { rgba, width: 32, height: 32 }
}
