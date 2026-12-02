//! Right-side panels: AI chat, themes, export, share, analytics.

use crate::native::state::{AiMsg, ChatLine, GammaApp};
use crate::native::{theme, widgets};
use eframe::egui;
use egui::{Color32, RichText};
use gammalocal_lib::models::Block;

impl GammaApp {
    pub fn rewrite_block(&mut self, ci: usize, bi: usize, action: &str) {
        let Some(card) = self.document.cards.get(ci) else { return };
        let Some(block) = card.blocks.get(bi) else { return };
        let text = match block {
            Block::Paragraph { md } => md.clone(),
            Block::Heading { text, .. } => text.clone(),
            Block::Quote { text, .. } => text.clone(),
            Block::Callout { md, .. } => md.clone(),
            Block::Code { code, .. } => code.clone(),
            Block::Bullets { items } | Block::Numbered { items } => items.join(" "),
            _ => return,
        };
        if text.trim().is_empty() {
            self.toast("Nothing to rewrite here.");
            return;
        }
        let context = format!("{}: {}", self.current_title, Self::card_title(card));
        let (msgs, opts) = gammalocal_lib::prompts::rewrite(action, &text, &context);
        let llama = self.llama.clone();
        let tx = self.tx.clone();
        let sem = self.ai_sem.clone();
        self.status_line = "AI rewriting…".into();
        self.rt.spawn(async move {
            let _permit = match sem.acquire().await {
                Ok(p) => p,
                Err(_) => {
                    let _ = tx.send(AiMsg::Error("AI is busy".into()));
                    return;
                }
            };
            match gammalocal_lib::llm::chat(llama, msgs, opts).await {
                Ok(out) => {
                    let _ = tx.send(AiMsg::RewriteDone(
                        Ok(out.trim().to_string()),
                        crate::native::state::RewindTarget::Block(ci, bi),
                    ));
                }
                Err(e) => {
                    let _ = tx.send(AiMsg::RewriteDone(
                        Err(e.to_string()),
                        crate::native::state::RewindTarget::Block(ci, bi),
                    ));
                }
            }
        });
    }

    pub fn generate_visual_for_card(&mut self, ci: usize) {
        let Some(card) = self.document.cards.get(ci) else { return };
        let theme = gammalocal_lib::themes::theme_or_default(&self.theme_id);
        let query = Self::card_title(card);
        let palette = format!(
            "#{}, #{}, #{} and white/black at low opacity",
            theme.colors.accent1, theme.colors.accent2, theme.colors.accent3
        );
        let (msgs, opts) = gammalocal_lib::prompts::visual_svg(theme.name, &palette, &query, "illustration");
        let llama = self.llama.clone();
        let tx = self.tx.clone();
        let sem = self.ai_sem.clone();
        self.status_line = "Generating illustration…".into();
        self.rt.spawn(async move {
            let _permit = match sem.acquire().await {
                Ok(p) => p,
                Err(_) => {
                    let _ = tx.send(AiMsg::Error("AI is busy".into()));
                    return;
                }
            };
            let svg = match gammalocal_lib::llm::chat(llama, msgs, opts).await {
                Ok(raw) => gammalocal_lib::svg_san::sanitize(&raw).ok(),
                Err(_) => None,
            };
            let svg = svg.unwrap_or_else(|| {
                let seed = query
                    .bytes()
                    .map(|b| b as u64)
                    .fold(7u64, |a, b| a.wrapping_mul(31).wrapping_add(b));
                gammalocal_lib::svg_san::fallback_svg(
                    theme.colors.accent1,
                    theme.colors.accent2,
                    theme.colors.accent3,
                    seed,
                )
            });
            let _ = tx.send(AiMsg::VisualFor(ci, svg));
        });
    }

    pub fn ai_panel(&mut self, ui: &mut egui::Ui) {
        let chat_height = ui.available_height() - 70.0;
        egui::ScrollArea::vertical().max_height(chat_height).id_salt("chat").show(ui, |ui| {
            for line in &self.chat {
                if line.role == "user" {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(45, 35, 90))
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(RichText::new(&line.text).color(Color32::from_rgb(238, 241, 250)));
                        });
                } else {
                    ui.label(RichText::new(&line.text).color(Color32::from_rgb(205, 214, 244)));
                }
                ui.add_space(8.0);
            }
            if self.chat_busy {
                ui.spinner();
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.chat_input)
                    .hint_text("Ask AI to help with this document…")
                    .desired_width(ui.available_width() - 60.0),
            );
            if (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || widgets::primary_button(ui, "Send") {
                self.send_chat();
            }
        });
    }

    fn send_chat(&mut self) {
        let q = self.chat_input.trim().to_string();
        if q.is_empty() || self.chat_busy {
            return;
        }
        self.chat.push(ChatLine { role: "user".into(), text: q.clone() });
        self.chat_input.clear();
        self.chat_busy = true;
        self.chat.push(ChatLine { role: "assistant".into(), text: String::new() });

        let doc_text = self.document.cards.iter()
            .map(|c| c.blocks.iter().map(|b| match b {
                Block::Paragraph { md } => md.clone(),
                Block::Heading { text, .. } => text.clone(),
                Block::Bullets { items } | Block::Numbered { items } => items.join(", "),
                Block::Quote { text, .. } => text.clone(),
                Block::Callout { md, .. } => md.clone(),
                Block::Stats { items } => items.iter().map(|s| format!("{} {}", s.value, s.label)).collect::<Vec<_>>().join(", "),
                Block::Code { code, .. } => code.clone(),
                _ => String::new(),
            }).collect::<Vec<_>>().join("\n"))
            .collect::<Vec<_>>().join("\n\n");

        let mut history: Vec<gammalocal_lib::llm::ChatMsg> = Vec::new();
        let relevant = self.chat.iter().take(self.chat.len().saturating_sub(2)).collect::<Vec<_>>();
        for line in relevant.iter().rev().take(6).rev() {
            history.push(gammalocal_lib::llm::ChatMsg {
                role: if line.role == "user" { "user".into() } else { "assistant".into() },
                content: line.text.clone(),
            });
        }

        let msgs = gammalocal_lib::prompts::chat_about(&self.current_title, &doc_text, &history, &q);
        let llama = self.llama.clone();
        let tx = self.tx.clone();
        let sem = self.ai_sem.clone();
        self.rt.spawn(async move {
            let _permit = match sem.acquire().await {
                Ok(p) => p,
                Err(_) => {
                    let _ = tx.send(AiMsg::Error("AI is busy".into()));
                    return;
                }
            };
            use futures::StreamExt;
            let opts = gammalocal_lib::llm::ChatOptions { temperature: 0.6, max_tokens: 500, ..Default::default() };
            let mut s = Box::pin(gammalocal_lib::llm::stream_chat(llama, msgs, opts));
            while let Some(item) = s.next().await {
                match item {
                    Ok(delta) => { let _ = tx.send(AiMsg::ChatDelta(delta)); }
                    Err(e) => {
                        let _ = tx.send(AiMsg::Error(e.to_string()));
                        return;
                    }
                }
            }
            let _ = tx.send(AiMsg::ChatDone);
        });
    }

    pub fn theme_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Themes").size(12.0).color(Color32::from_rgb(154, 163, 189)));
        ui.add_space(6.0);
        egui::Grid::new("theme_grid").num_columns(2).spacing([10.0, 10.0]).show(ui, |ui| {
            for (i, t) in gammalocal_lib::themes::THEMES.iter().enumerate() {
                let a1 = theme::color(t.colors.accent1);
                let a2 = theme::color(t.colors.accent2);
                let surface = theme::color(t.colors.surface);
                let text_c = theme::color(t.colors.text);
                let active = self.theme_id == t.id;
                let resp = egui::Frame::new()
                    .fill(surface)
                    .corner_radius(egui::CornerRadius::same(12))
                    .stroke(if active {
                        egui::Stroke::new(2.0, Color32::from_rgb(109, 94, 242))
                    } else {
                        egui::Stroke::new(1.0, Color32::from_white_alpha(20))
                    })
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_width(140.0);
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 34.0), egui::Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(rect, egui::CornerRadius::same(8), a1);
                        let half = egui::Rect::from_min_max(egui::pos2(rect.center().x, rect.min.y), rect.max);
                        painter.rect_filled(half, egui::CornerRadius::same(8), a2);
                        ui.add_space(6.0);
                        ui.label(RichText::new(t.name).strong().color(text_c));
                        ui.label(RichText::new(t.id).size(10.0).color(text_c.linear_multiply(0.65)));
                    }).response;
                if resp.clicked() {
                    self.theme_id = t.id.to_string();
                    self.current_theme = t.id.to_string();
                    self.mark_dirty();
                }
                if i % 2 == 1 { ui.end_row(); }
            }
        });
        ui.add_space(16.0);
        ui.label(RichText::new("AI visual style for future cards").size(12.0).color(Color32::from_rgb(154, 163, 189)));
        let mut style = self.document.visual_style.clone();
        egui::ComboBox::from_id_salt("visual_style")
            .selected_text(&style)
            .show_ui(ui, |ui| {
                for s in ["illustration", "abstract", "icons", "none"] {
                    ui.selectable_value(&mut style, s.to_string(), s);
                }
            });
        if style != self.document.visual_style {
            self.document.visual_style = style;
            self.mark_dirty();
        }
    }

    pub fn export_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Download").size(12.0).color(Color32::from_rgb(154, 163, 189)));
        ui.add_space(6.0);
        for (fmt, label, ext) in [
            ("pptx", "PowerPoint", ".pptx"),
            ("docx", "Word", ".docx"),
            ("pdf", "PDF", ".pdf"),
            ("html", "Web page", ".html"),
            ("md", "Markdown", ".md"),
            ("json", "JSON", ".json"),
        ] {
            let resp = egui::Frame::new()
                .fill(Color32::from_rgb(28, 32, 48))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(label).color(Color32::from_rgb(238, 241, 250)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(ext).size(10.0).color(Color32::from_rgb(154, 163, 189)));
                        });
                    });
                }).response;
            if resp.clicked() {
                self.export_now(fmt);
            }
            ui.add_space(6.0);
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Exports are saved to ~/Documents/GammaLocal (or GAMMA_EXPORT_DIR).")
            .size(11.0).color(Color32::from_rgb(154, 163, 189)));
    }

    fn export_now(&mut self, fmt: &str) {
        let Some(_id) = self.current_id.clone() else { return };
        self.save_now();
        let format = match gammalocal_lib::office::ExportFormat::parse(fmt) {
            Ok(f) => f,
            Err(e) => { self.toast(format!("Export failed: {e}")); return; }
        };
        // Desktop exports go to a user-visible folder rather than /tmp.
        let mut cfg = (*self.cfg).clone();
        let export_dir = std::env::var("GAMMA_EXPORT_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| dirs_home().join("Documents/GammaLocal"));
        cfg.export_dir = export_dir;
        let title = self.current_title.clone();
        let kind = self.current_kind.clone();
        let theme = self.current_theme.clone();
        let doc = self.document.clone();
        match gammalocal_lib::office::export(&cfg, &title, &kind, &theme, &doc, format) {
            Ok(file) => {
                self.toast(format!("Exported to {}", file.path.display()));
                let _ = self.db.track_event(self.current_id.as_deref().unwrap_or(""), "export", "desktop");
            }
            Err(e) => self.toast(format!("Export failed: {e}")),
        }
    }

    pub fn share_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Publish as webpage").size(12.0).color(Color32::from_rgb(154, 163, 189)));
        ui.add_space(6.0);
        ui.label(RichText::new("Served by the GammaLocal web server (./run.sh) on this machine.").size(11.0).color(Color32::from_rgb(154, 163, 189)));
        ui.add_space(10.0);
        let label = if self.share_enabled { "Disable public link" } else { "Create public link" };
        if widgets::primary_button(ui, label) {
            if let Some(id) = self.current_id.clone() {
                let enable = !self.share_enabled;
                let slug = self.share_slug.clone().unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string()[..12].to_string());
                match self.db.set_share(&id, enable, &slug) {
                    Ok(row) => {
                        self.share_enabled = row.share_enabled;
                        self.share_slug = row.share_slug;
                        self.toast(if enable { "Public link enabled" } else { "Link disabled" });
                    }
                    Err(e) => self.toast(format!("Share failed: {e}")),
                }
            }
        }
        if let Some(slug) = &self.share_slug {
            if self.share_enabled {
                ui.add_space(10.0);
                let url = format!("http://127.0.0.1:{}/s/{}", self.cfg.bind_port, slug);
                egui::Frame::new()
                    .fill(Color32::from_rgb(28, 32, 48))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&url).size(11.0).color(Color32::from_rgb(154, 163, 189)));
                    });
                ui.add_space(6.0);
                if widgets::secondary_button(ui, "Copy link") {
                    ui.ctx().copy_text(url.clone());
                    self.toast("Link copied");
                }
            }
        }
    }

    pub fn refresh_analytics(&mut self) {
        if let Some(id) = &self.current_id {
            self.analytics = self.db.analytics(id).ok();
        }
    }

    pub fn analytics_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Engagement").size(12.0).color(Color32::from_rgb(154, 163, 189)));
        ui.add_space(8.0);
        let Some(a) = &self.analytics else {
            ui.label("No analytics yet.");
            if widgets::secondary_button(ui, "Refresh") { self.refresh_analytics(); }
            return;
        };
        for (label, key) in [("Views", "views"), ("Unique visitors", "unique_visitors"), ("Exports", "exports")] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).color(Color32::from_rgb(238, 241, 250)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(a[key].to_string()).strong().size(16.0).color(Color32::from_rgb(238, 241, 250)));
                });
            });
            ui.separator();
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Last 30 days").size(12.0).color(Color32::from_rgb(154, 163, 189)));
        if let Some(daily) = a["daily"].as_array() {
            let max = daily.iter().filter_map(|d| d["views"].as_i64()).max().unwrap_or(1).max(1);
            ui.horizontal(|ui| {
                for d in daily {
                    let views = d["views"].as_i64().unwrap_or(0);
                    let h = (views as f32 / max as f32) * 70.0 + 3.0;
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 80.0), egui::Sense::hover());
                    let bar = egui::Rect::from_min_max(
                        egui::pos2(rect.min.x, rect.max.y - h),
                        egui::pos2(rect.max.x, rect.max.y),
                    );
                    ui.painter().rect_filled(bar, egui::CornerRadius::same(3), Color32::from_rgb(109, 94, 242));
                }
            });
        }
    }
}

fn dirs_home() -> std::path::PathBuf {
    std::env::var("HOME").map(std::path::PathBuf::from).unwrap_or_else(|_| std::path::PathBuf::from("."))
}

