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
        if self.show_continue {
            self.continue_modal(ctx);
        }
        if self.generating {
            self.generation_overlay(ctx);
        }
    }

    fn create_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.show_create;
        egui::Window::new("Create with AI")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(720.0)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 50.0))
            .show(ctx, |ui| {
                ui.label(RichText::new("Already have existing gammas? Use a template!").color(Color32::from_rgb(154, 163, 189)));
                ui.add_space(10.0);
                // Gamma-style tab bar
                ui.horizontal(|ui| {
                    for (i, label) in ["Generate", "Paste in text", "Create from template", "Import file or URL"].iter().enumerate() {
                        if ui.selectable_label(self.create_tab == i, *label).clicked() {
                            self.create_tab = i;
                        }
                    }
                });
                ui.separator();
                match self.create_tab {
                    0 => self.generate_form(ui),
                    1 => self.paste_form(ui),
                    2 => self.template_form(ui),
                    _ => self.import_form(ui),
                }
            });
        self.show_create = open;
    }

    fn generate_form(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("What would you like to create today?").size(18.0).strong());
        ui.add_space(10.0);
        // Format tabs (Gamma: Presentation, Webpage, Document, Social Graphic)
        ui.horizontal(|ui| {
            for (k, label) in [
                ("presentation", "Presentation"),
                ("webpage", "Webpage"),
                ("document", "Document"),
                ("social", "Social Graphic"),
            ] {
                let selected = self.gen_kind == k;
                let btn = egui::Button::new(RichText::new(label).color(if selected { Color32::WHITE } else { Color32::from_rgb(154, 163, 189) }))
                    .fill(if selected { Color32::from_rgb(109, 94, 242) } else { Color32::from_rgb(28, 32, 48) })
                    .corner_radius(egui::CornerRadius::same(8));
                if ui.add(btn).clicked() {
                    self.gen_kind = k.into();
                }
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label("Slides");
            egui::ComboBox::from_id_salt("slides")
                .selected_text(format!("{} cards", self.gen_count))
                .show_ui(ui, |ui| {
                    for n in [4usize, 6, 8, 10, 12, 16, 20] {
                        ui.selectable_value(&mut self.gen_count, n, format!("{n} cards"));
                    }
                });
            ui.add_space(10.0);
            ui.label("Tone");
            egui::ComboBox::from_id_salt("tone")
                .selected_text(&self.gen_tone)
                .show_ui(ui, |ui| {
                    for t in ["professional", "casual", "persuasive", "academic", "fun"] {
                        ui.selectable_value(&mut self.gen_tone, t.to_string(), t);
                    }
                });
            ui.add_space(10.0);
            ui.label("Theme");
            let theme_name = gammalocal_lib::themes::theme_or_default(&self.gen_theme).name;
            egui::ComboBox::from_id_salt("theme_pick")
                .selected_text(theme_name)
                .show_ui(ui, |ui| {
                    for t in gammalocal_lib::themes::THEMES.iter() {
                        ui.selectable_value(&mut self.gen_theme, t.id.to_string(), t.name);
                    }
                });
        });
        ui.add_space(10.0);
        ui.label("Describe what you'd like to make");
        ui.add(
            egui::TextEdit::multiline(&mut self.gen_prompt)
                .hint_text("e.g. A pitch deck for a meal-planning app for busy parents")
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);
        ui.label(RichText::new("Example prompts").size(12.0).color(Color32::from_rgb(154, 163, 189)));
        ui.horizontal_wrapped(|ui| {
            for ex in [
                "Developing visual concepts for a new packaging design",
                "Exploring the history of jazz music",
                "The health benefits of bananas",
                "Student learning assessments",
                "Developing and executing a content strategy for a blog or YouTube channel",
                "Brand strategy and positioning for an AI startup",
            ] {
                let resp = egui::Frame::new()
                    .fill(Color32::from_rgb(28, 32, 48))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_max_width(200.0);
                        ui.label(RichText::new(ex).size(11.0).color(Color32::from_rgb(205, 214, 244)));
                    }).response;
                if resp.clicked() {
                    self.gen_prompt = ex.to_string();
                }
                ui.add_space(6.0);
            }
        });
        ui.add_space(10.0);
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

    fn paste_form(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Paste in text").size(18.0).strong());
        ui.add_space(6.0);
        ui.label(RichText::new("Create from notes, an outline, or existing content").color(Color32::from_rgb(154, 163, 189)));
        ui.add_space(10.0);
        ui.add(
            egui::TextEdit::multiline(&mut self.gen_prompt)
                .hint_text("Paste your notes or an outline. Use # for the title and ## for each card.")
                .desired_rows(10)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(12.0);
        if widgets::primary_button(ui, "Build from text") {
            self.build_from_pasted_text();
        }
    }

    fn build_from_pasted_text(&mut self) {
        if self.gen_prompt.trim().is_empty() {
            self.toast("Paste some text first.");
            return;
        }
        let imported = gammalocal_lib::office::import_from_text(&self.gen_prompt, &self.gen_kind);
        let id = uuid::Uuid::new_v4().to_string();
        let meta = serde_json::json!({"card_count": imported.document.cards.len(), "pasted": true});
        if let Ok(row) = self.db.insert_doc(&id, &imported.title, &imported.kind, &self.gen_theme, &imported.document, &meta) {
            self.show_create = false;
            self.gen_prompt.clear();
            self.refresh_docs();
            self.open_doc(&row.id);
            self.toast("Draft created from your text — keep building!");
        }
    }

    fn template_form(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Explore templates").size(18.0).strong());
        ui.add_space(4.0);
        ui.label(RichText::new("Professionally designed templates to help you get started quickly").color(Color32::from_rgb(154, 163, 189)));
        ui.add_space(10.0);
        let templates = super::template_defs();
        egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
            ui.columns(2, |cols| {
                for (i, t) in templates.iter().enumerate() {
                    let col = &mut cols[i % 2];
                    let resp = widgets::card_frame().show(col, |ui| {
                        ui.set_min_height(90.0);
                        ui.label(RichText::new(t.title).strong());
                        ui.add_space(4.0);
                        ui.label(RichText::new(t.desc).size(11.0).color(Color32::from_rgb(154, 163, 189)));
                        ui.add_space(6.0);
                        ui.label(RichText::new(format!("{} · {}", t.kind, t.theme)).size(10.0).color(Color32::from_rgb(109, 94, 242)));
                    }).response;
                    if resp.clicked() {
                        self.use_template(t);
                        self.show_create = false;
                    }
                }
            });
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

    pub fn continue_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.show_continue;
        egui::Window::new("Continue this draft")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 80.0))
            .show(ctx, |ui| {
                ui.label(RichText::new("Pick up where you left off — AI will add new cards that build on what's already here.").color(Color32::from_rgb(154, 163, 189)));
                ui.add_space(10.0);
                ui.label("What should the next part cover?");
                ui.add(
                    egui::TextEdit::multiline(&mut self.continue_prompt)
                        .hint_text("e.g. Add the market analysis and competitive landscape sections")
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Cards to add");
                    egui::ComboBox::from_id_salt("continue_count")
                        .selected_text(format!("{}", self.continue_card_count))
                        .show_ui(ui, |ui| {
                            for n in [2usize, 3, 4, 5, 6, 8, 10] {
                                ui.selectable_value(&mut self.continue_card_count, n, format!("{n}"));
                            }
                        });
                });
                ui.add_space(10.0);
                ui.label(RichText::new(format!("Existing cards: {}", self.document.cards.len())).size(11.0).color(Color32::from_rgb(154, 163, 189)));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if widgets::primary_button(ui, "✨ Continue draft") {
                        self.start_continue_outline();
                    }
                    if widgets::secondary_button(ui, "Cancel") {
                        self.show_continue = false;
                    }
                });
            });
        self.show_continue = open;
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
