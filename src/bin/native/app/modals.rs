//! Create wizard (AI / blank / import / URL), outline review and generation overlay.

use crate::native::state::{AiMsg, GammaApp};
use crate::native::{theme, widgets};
use eframe::egui;
use egui::{Color32, RichText};
use gammalocal_lib::models::Document;

impl GammaApp {
    pub fn modals_ui(&mut self, ctx: &egui::Context) {
        if self.show_create {
            self.create_modal(ctx);
        }
        if self.generating {
            self.generation_overlay(ctx);
        }
    }

    fn create_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.show_create;
        egui::Window::new("Create something new")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(640.0)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 60.0))
            .show(ctx, |ui| {
                ui.label(RichText::new("The AI runs on this machine — your ideas stay yours.").color(Color32::from_rgb(154, 163, 189)));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    for (i, label) in ["AI generate", "Blank", "Import file", "Import URL"].iter().enumerate() {
                        if ui.selectable_label(self.create_tab == i, *label).clicked() {
                            self.create_tab = i;
                        }
                    }
                });
                ui.separator();
                match self.create_tab {
                    0 => self.ai_create_form(ui),
                    1 => self.blank_form(ui),
                    2 => self.import_form(ui),
                    _ => self.import_url_form(ui),
                }
            });
        self.show_create = open;
    }

    fn ai_create_form(&mut self, ui: &mut egui::Ui) {
        ui.label("What do you want to make?");
        ui.add(
            egui::TextEdit::multiline(&mut self.gen_prompt)
                .hint_text("e.g. A pitch deck for a meal-planning app for busy parents, with market size and a 12-month roadmap")
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);
        ui.label("Format");
        ui.horizontal(|ui| {
            for (k, label) in [("presentation", "📊 Presentation"), ("document", "📄 Document"), ("webpage", "🌐 Webpage")] {
                if ui.selectable_label(self.gen_kind == k, label).clicked() {
                    self.gen_kind = k.into();
                }
            }
        });
        ui.add_space(8.0);
        ui.label("Number of cards");
        ui.add(egui::Slider::new(&mut self.gen_count, 2..=20).text("cards"));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Tone");
            egui::ComboBox::from_id_salt("tone")
                .selected_text(&self.gen_tone)
                .show_ui(ui, |ui| {
                    for t in ["professional", "casual", "persuasive", "academic", "fun"] {
                        ui.selectable_value(&mut self.gen_tone, t.to_string(), t);
                    }
                });
        });
        ui.add_space(8.0);
        ui.label("Audience (optional)");
        ui.add(
            egui::TextEdit::singleline(&mut self.gen_audience)
                .hint_text("e.g. seed-stage investors, new hires, clients…")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(8.0);
        ui.label("Theme");
        ui.horizontal_wrapped(|ui| {
            for t in gammalocal_lib::themes::THEMES.iter() {
                let a1 = theme::color(t.colors.accent1);
                let a2 = theme::color(t.colors.accent2);
                if widgets::theme_swatch(ui, t.name, a1, a2, self.gen_theme == t.id) {
                    self.gen_theme = t.id.to_string();
                }
                ui.add_space(6.0);
            }
        });
        ui.add_space(8.0);
        ui.checkbox(&mut self.gen_visuals, "Generate AI illustrations for each card");
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if widgets::primary_button(ui, "✨ Generate") {
                self.start_outline();
            }
            if widgets::secondary_button(ui, "Cancel") {
                self.show_create = false;
            }
        });
    }

    fn blank_form(&mut self, ui: &mut egui::Ui) {
        ui.columns(3, |cols| {
            self.blank_tile(&mut cols[0], "📊", "Blank presentation", "16:9 deck.", "presentation");
            self.blank_tile(&mut cols[1], "📄", "Blank document", "Continuous-flow.", "document");
            self.blank_tile(&mut cols[2], "🌐", "Blank webpage", "Publishable page.", "webpage");
        });
    }

    fn blank_tile(&mut self, ui: &mut egui::Ui, icon: &str, title: &str, desc: &str, kind: &str) {
        let resp = widgets::card_frame().show(ui, |ui| {
            ui.set_min_height(110.0);
            ui.label(RichText::new(icon).size(24.0));
            ui.label(RichText::new(title).strong());
            ui.label(RichText::new(desc).size(11.0).color(Color32::from_rgb(154, 163, 189)));
        }).response;
        if resp.clicked() {
            self.create_blank(kind);
            self.show_create = false;
        }
    }

    fn import_form(&mut self, ui: &mut egui::Ui) {
        ui.label("Path to a local file (md, txt, html, docx, pptx, pdf)");
        ui.add(
            egui::TextEdit::singleline(&mut self.import_path)
                .hint_text("/home/you/Documents/notes.md")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(12.0);
        if widgets::primary_button(ui, "Import file") {
            self.import_file_now();
        }
    }

    fn import_url_form(&mut self, ui: &mut egui::Ui) {
        ui.label("Public URL (private addresses are blocked)");
        ui.add(
            egui::TextEdit::singleline(&mut self.import_url)
                .hint_text("https://example.com/article")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(12.0);
        if widgets::primary_button(ui, "Import page") {
            self.import_url_now();
        }
    }

    fn import_file_now(&mut self) {
        let path = self.import_path.trim().to_string();
        if path.is_empty() {
            self.toast("Enter a file path first");
            return;
        }
        let p = std::path::Path::new(&path);
        let bytes = match std::fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                self.toast(format!("Cannot read file: {e}"));
                return;
            }
        };
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("import");
        match gammalocal_lib::office::import_file(&self.cfg, name, &bytes) {
            Ok(imported) => {
                let id = uuid::Uuid::new_v4().to_string();
                let meta = serde_json::json!({"card_count": imported.document.cards.len(), "imported": true});
                if let Ok(row) = self.db.insert_doc(&id, &imported.title, &imported.kind, "aurora", &imported.document, &meta) {
                    self.show_create = false;
                    self.import_path.clear();
                    self.refresh_docs();
                    self.open_doc(&row.id);
                    self.toast("Imported");
                }
            }
            Err(e) => self.toast(format!("Import failed: {e}")),
        }
    }

    fn import_url_now(&mut self) {
        let url = self.import_url.trim().to_string();
        if !url.starts_with("http://") && !url.starts_with("https://") {
            self.toast("Enter a full http(s) URL");
            return;
        }
        let tx = self.tx.clone();
        let rt = self.rt.clone();
        let db = self.db.clone();
        self.status_line = "Fetching page…".into();
        rt.spawn(async move {
            let result = async {
                let (page_url, _addr) = gammalocal_lib::ssrf::validate_url(&url)?;
                let (html, content_type) = gammalocal_lib::ssrf::guarded_fetch(page_url.as_str()).await?;
                let text = if content_type.contains("text/plain") {
                    String::from_utf8_lossy(html.as_bytes()).into_owned()
                } else if content_type.contains("text/html") || content_type.contains("xml") || content_type.is_empty() {
                    gammalocal_lib::ssrf::html_to_text(&html)
                } else {
                    return Err(gammalocal_lib::errors::AppError::Import(format!("unsupported content type '{content_type}'")));
                };
                if text.trim().len() < 20 {
                    return Err(gammalocal_lib::errors::AppError::Import("page contained no readable text".into()));
                }
                let mut imported = gammalocal_lib::office::import_from_text(&text, "webpage");
                if imported.title == "Imported document" {
                    imported.title = page_url.host_str().unwrap_or("Web page").to_string();
                }
                let id = uuid::Uuid::new_v4().to_string();
                let meta = serde_json::json!({"card_count": imported.document.cards.len(), "imported_from": url});
                let row = db.insert_doc(&id, &imported.title.chars().take(200).collect::<String>(), &imported.kind, "aurora", &imported.document, &meta)?;
                Ok::<_, gammalocal_lib::errors::AppError>(row.id)
            }.await;
            match result {
                Ok(id) => { let _ = tx.send(AiMsg::OpenDoc(id)); }
                Err(e) => { let _ = tx.send(AiMsg::Error(format!("Import failed: {e}"))); }
            }
        });
        self.show_create = false;
    }

    fn start_outline(&mut self) {
        if self.gen_prompt.trim().len() < 3 {
            self.toast("Tell me what to make first.");
            return;
        }
        let prompt = self.gen_prompt.clone();
        let kind = self.gen_kind.clone();
        let count = self.gen_count;
        let tone = self.gen_tone.clone();
        let audience = self.gen_audience.clone();
        let theme_id = self.gen_theme.clone();
        let llama = self.llama.clone();
        let db = self.db.clone();
        let tx = self.tx.clone();
        let rt = self.rt.clone();
        let sem = self.ai_sem.clone();
        self.status_line = "Designing the outline…".into();
        rt.spawn(async move {
            let _permit = match sem.acquire().await {
                Ok(p) => p,
                Err(_) => {
                    let _ = tx.send(AiMsg::Error("AI is busy".into()));
                    return;
                }
            };
            let theme = gammalocal_lib::themes::theme_or_default(&theme_id);
            let (msgs, opts) = gammalocal_lib::prompts::outline(&prompt, &kind, count, &tone, &audience, theme.name);
            let result: Result<serde_json::Value, String> = async {
                let parsed: serde_json::Value = gammalocal_lib::llm::chat_json(llama, msgs, opts).await.map_err(|e| e.to_string())?;
                let doc = Document { subtitle: parsed["subtitle"].as_str().unwrap_or("").to_string(), cards: vec![], visual_style: "illustration".into() };
                let meta = serde_json::json!({
                    "gen_prompt": prompt,
                    "outline": parsed["cards"],
                    "card_count": parsed["cards"].as_array().map(|a| a.len()).unwrap_or(0),
                });
                let id = uuid::Uuid::new_v4().to_string();
                let title = parsed["title"].as_str().unwrap_or("Untitled").to_string();
                db.insert_doc(&id, &title, &kind, &theme_id, &doc, &meta).map_err(|e| e.to_string())?;
                Ok(serde_json::json!({
                    "doc_id": id,
                    "title": title,
                    "subtitle": doc.subtitle,
                    "theme": theme_id,
                    "cards": parsed["cards"],
                }))
            }.await;
            match result {
                Ok(v) => { let _ = tx.send(AiMsg::OutlineDone(Ok(v))); }
                Err(e) => { let _ = tx.send(AiMsg::OutlineDone(Err(e))); }
            }
        });
    }

    fn generation_overlay(&mut self, ctx: &egui::Context) {
        let done = self.gen_card_texts.iter().filter(|t| !t.is_empty()).count();
        let total = self.gen_card_texts.len().max(1);
        let mut close = false;
        egui::Window::new("Generating your draft")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(format!("Cards: {}/{} — you can watch the first draft appear in the editor.", done, total));
                ui.add_space(8.0);
                let progress = (done as f32) / (total as f32);
                ui.add(egui::ProgressBar::new(progress).show_percentage());
                ui.add_space(8.0);
                if self.generating {
                    if ui.button("Stop").clicked() {
                        close = true;
                    }
                } else if ui.button("Done").clicked() {
                    close = true;
                }
            });
        if close {
            self.generating = false;
        }
    }
}

// AiMsg is imported at the top of this module.
