//! Desktop application UI — GammaLocal as a native egui window.

pub mod editor;
pub mod modals;
pub mod panels;

use crate::native::state::{DocMeta, GammaApp, Panel, View};
use crate::native::widgets;
use eframe::egui;
use egui::Color32;
use gammalocal_lib::models::Document;

impl eframe::App for GammaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_ai();
        self.maybe_autosave();

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.view == View::Present {
                self.view = View::Editor;
            } else {
                self.panel = Panel::None;
            }
        }

        match self.view {
            View::Present => self.present_ui(ctx),
            View::Editor => self.editor_ui(ctx),
            View::Dashboard => self.dashboard_ui(ctx),
        }

        // Global status toast
        if !self.status_line.is_empty() {
            let age = self.last_edit.elapsed().as_secs_f32();
            if age < 4.0 {
                egui::Area::new(egui::Id::new("toast"))
                    .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -24.0))
                    .show(ctx, |ui| {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(26, 30, 46))
                            .stroke(egui::Stroke::new(1.0, Color32::from_rgb(60, 66, 96)))
                            .corner_radius(egui::CornerRadius::same(12))
                            .inner_margin(egui::Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(&self.status_line).color(Color32::from_rgb(238, 241, 250)));
                            });
                    });
                ctx.request_repaint();
            } else {
                self.status_line.clear();
            }
        }

        ctx.request_repaint_after(std::time::Duration::from_millis(200));
    }
}

impl GammaApp {
    pub fn top_bar(&mut self, ui: &mut egui::Ui, show_back: bool) {
        ui.horizontal(|ui| {
            if show_back && widgets::ghost_button(ui, "← Dashboard") {
                self.save_now();
                self.view = View::Dashboard;
                self.refresh_docs();
            }
            ui.add_space(6.0);
            ui.label(egui::RichText::new("✦ GammaLocal").size(17.0).strong().color(Color32::from_rgb(109, 94, 242)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dot = if self.ai_ready { Color32::from_rgb(79, 216, 140) } else { Color32::from_rgb(247, 183, 49) };
                let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.0, dot);
                let status = if self.ai_ready { format!("AI ready · {}", self.ai_model) } else { "AI warming…".into() };
                ui.label(egui::RichText::new(status).size(12.0).color(Color32::from_rgb(154, 163, 189)));
            });
        });
        ui.separator();
    }

    pub fn dashboard_ui(&mut self, ctx: &egui::Context) {
        let mut search_changed = false;
        // Gamma-style top bar with workspace context and primary action.
        egui::TopBottomPanel::top("dash_top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("✦ GammaLocal")
                        .size(17.0)
                        .strong()
                        .color(egui::Color32::from_rgb(109, 94, 242)),
                );
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("Personal Workspace")
                        .size(12.0)
                        .color(egui::Color32::from_rgb(154, 163, 189)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::primary_button(ui, "+ New gamma") {
                        self.show_create = true;
                        self.create_tab = 0;
                    }
                    let dot = if self.ai_ready {
                        egui::Color32::from_rgb(79, 216, 140)
                    } else {
                        egui::Color32::from_rgb(247, 183, 49)
                    };
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 4.0, dot);
                    let status = if self.ai_ready {
                        format!("AI ready · {}", self.ai_model)
                    } else {
                        "AI warming…".into()
                    };
                    ui.label(
                        egui::RichText::new(status)
                            .size(12.0)
                            .color(egui::Color32::from_rgb(154, 163, 189)),
                    );
                });
            });
        });
        // Gamma-style left sidebar: workspace, nav, folders, trash.
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .default_width(236.0)
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(17, 19, 28))
                    .inner_margin(egui::Margin::symmetric(14, 16)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("✦ GammaLocal")
                        .size(17.0)
                        .strong()
                        .color(egui::Color32::from_rgb(109, 94, 242)),
                );
                ui.label(
                    egui::RichText::new("Personal Workspace · Free")
                        .size(11.0)
                        .color(egui::Color32::from_rgb(154, 163, 189)),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Gammas")
                        .size(12.0)
                        .color(egui::Color32::from_rgb(154, 163, 189)),
                );
                for (label, kind) in [
                    ("All", "all"),
                    ("Presentations", "presentation"),
                    ("Documents", "document"),
                    ("Webpages", "webpage"),
                ] {
                    let selected = self.filter_kind == kind;
                    if ui
                        .selectable_label(
                            selected,
                            egui::RichText::new(label).color(if selected {
                                egui::Color32::WHITE
                            } else {
                                egui::Color32::from_rgb(200, 206, 224)
                            }),
                        )
                        .clicked()
                    {
                        self.filter_kind = kind.into();
                    }
                }
                ui.add_space(10.0);
                for label in ["Shared with you", "Sites", "API generated"] {
                    ui.label(
                        egui::RichText::new(label)
                            .size(12.0)
                            .color(egui::Color32::from_rgb(200, 206, 224)),
                    );
                }
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("FOLDERS")
                        .size(10.0)
                        .color(egui::Color32::from_rgb(120, 128, 150)),
                );
                ui.label(
                    egui::RichText::new("Folders you create will show up here")
                        .size(11.0)
                        .color(egui::Color32::from_rgb(120, 128, 150)),
                );
                ui.add_space(4.0);
                if widgets::ghost_button(ui, "+ Create folder") {
                    self.status_line = "Folders are coming soon".into();
                    self.last_edit = std::time::Instant::now();
                }
                ui.add_space(14.0);
                if widgets::ghost_button(ui, "🗑 Trash") {
                    self.status_line = "Trash is available in the web UI".into();
                    self.last_edit = std::time::Instant::now();
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(8.0);
                    if widgets::ghost_button(ui, "⚙ Settings") {
                        self.status_line = "Settings: use env vars (see README)".into();
                        self.last_edit = std::time::Instant::now();
                    }
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.top_bar(ui, false);
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Gammas").size(24.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.filter_query)
                                .hint_text("Search  ⌘K")
                                .desired_width(220.0),
                        );
                        if resp.changed() {
                            search_changed = true;
                        }
                        if ui.button("Grid").clicked() {}
                        if ui.button("List").clicked() {}
                    });
                });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Pick up where you left off — or start something new.")
                        .size(13.0)
                        .color(Color32::from_rgb(154, 163, 189)),
                );
                ui.add_space(18.0);

                // CTA grid
                ui.columns(3, |cols| {
                    self.cta(&mut cols[0], "✨", "Create with AI", "Prompt, paste notes, or import — AI builds a polished draft.", true);
                    self.cta(&mut cols[1], "📊", "New presentation", "Start from a blank 16:9 deck.", false);
                    self.cta(&mut cols[2], "📄", "New document", "Write a report, guide or notes.", false);
                });
                ui.columns(3, |cols| {
                    self.cta(&mut cols[0], "🌐", "New webpage", "A shareable single-page site.", false);
                    self.cta(&mut cols[1], "📥", "Import file", "Markdown, Word, PowerPoint, PDF, text.", false);
                    self.cta(&mut cols[2], "🔗", "Import from URL", "Turn a public web page into cards.", false);
                });

                ui.add_space(20.0);
                widgets::section_title(ui, "Your documents");
                if self.docs.is_empty() {
                    widgets::card_frame().show(ui, |ui| {
                        ui.label(egui::RichText::new("No documents yet. Create one with AI, pick a template, or import a file.").color(Color32::from_rgb(154, 163, 189)));
                    });
                }
                let mut open_id: Option<String> = None;
                let mut delete_id: Option<String> = None;
                let mut duplicate_id: Option<String> = None;
                let visible: Vec<DocMeta> = self.docs.iter().filter(|d| {
                    (self.filter_kind == "all" || d.kind == self.filter_kind)
                        && (self.filter_query.is_empty()
                            || d.title.to_lowercase().contains(&self.filter_query.to_lowercase()))
                }).cloned().collect();
                if visible.is_empty() {
                    widgets::card_frame().show(ui, |ui| {
                        ui.label(egui::RichText::new("No gammas match this filter.").color(Color32::from_rgb(154, 163, 189)));
                    });
                }
                ui.columns(3, |cols| {
                    for (i, doc) in visible.iter().enumerate() {
                        let col = &mut cols[i % 3];
                        let resp = widgets::card_frame().show(col, |ui| {
                            ui.set_min_height(118.0);
                            ui.horizontal(|ui| {
                                let (label, bg) = match doc.kind.as_str() {
                                    "document" => ("DOCUMENT", Color32::from_rgb(70, 60, 20)),
                                    "webpage" => ("WEBPAGE", Color32::from_rgb(20, 60, 70)),
                                    _ => ("PRESENTATION", Color32::from_rgb(45, 35, 90)),
                                };
                                widgets::pill(ui, label, bg, Color32::from_rgb(185, 177, 255));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("🗑").clicked() { delete_id = Some(doc.id.clone()); }
                                    if ui.small_button("⧉").clicked() { duplicate_id = Some(doc.id.clone()); }
                                });
                            });
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(&doc.title).size(15.0).strong());
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(format!("{} cards · {}", doc.card_count, doc.updated_at.chars().take(10).collect::<String>()))
                                .size(11.0).color(Color32::from_rgb(154, 163, 189)));
                            if doc.share_enabled {
                                ui.label(egui::RichText::new("● public").size(11.0).color(Color32::from_rgb(79, 216, 140)));
                            }
                        }).response;
                        if resp.clicked() {
                            open_id = Some(doc.id.clone());
                        }
                    }
                });
                if let Some(id) = open_id { self.open_doc(&id); }
                if let Some(id) = delete_id {
                    let _ = self.db.trash_doc(&id);
                    self.refresh_docs();
                }
                if let Some(id) = duplicate_id { self.duplicate_doc(&id); }

                ui.add_space(20.0);
                widgets::section_title(ui, "Templates");
                ui.columns(3, |cols| {
                    let templates = template_defs();
                    for (i, t) in templates.iter().enumerate() {
                        let col = &mut cols[i % 3];
                        let resp = widgets::card_frame().show(col, |ui| {
                            ui.label(egui::RichText::new(t.title).size(14.0).strong());
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(t.desc).size(11.0).color(Color32::from_rgb(154, 163, 189)));
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new(format!("{} · {}", t.kind, t.theme)).size(10.0).color(Color32::from_rgb(109, 94, 242)));
                        }).response;
                        if resp.clicked() {
                            self.use_template(t);
                        }
                    }
                });
                ui.add_space(30.0);
            });
        });
        if search_changed {
            // no-op: filtering is applied on the next frame via filter_query
        }
    }

    fn cta(&mut self, ui: &mut egui::Ui, icon: &str, title: &str, desc: &str, primary: bool) {
        let frame = if primary {
            widgets::card_frame().fill(Color32::from_rgb(48, 40, 95))
        } else {
            widgets::card_frame()
        };
        let resp = frame.show(ui, |ui| {
            ui.set_min_height(96.0);
            ui.label(egui::RichText::new(icon).size(22.0));
            ui.add_space(4.0);
            ui.label(egui::RichText::new(title).size(14.0).strong());
            ui.add_space(2.0);
            ui.label(egui::RichText::new(desc).size(11.0).color(Color32::from_rgb(154, 163, 189)));
        }).response;
        if resp.clicked() {
            match title {
                "Create with AI" => { self.show_create = true; self.create_tab = 0; }
                "New presentation" => { self.create_blank("presentation"); }
                "New document" => { self.create_blank("document"); }
                "New webpage" => { self.create_blank("webpage"); }
                "Import file" => { self.show_create = true; self.create_tab = 2; }
                "Import from URL" => { self.show_create = true; self.create_tab = 3; }
                _ => {}
            }
        }
    }

    pub fn create_blank(&mut self, kind: &str) {
        let id = uuid::Uuid::new_v4().to_string();
        let doc = gammalocal_lib::models::Document { subtitle: String::new(), cards: vec![], visual_style: "illustration".into() };
        let meta = serde_json::json!({"card_count": 0});
        if let Ok(row) = self.db.insert_doc(&id, "Untitled", kind, "aurora", &doc, &meta) {
            self.open_doc(&row.id);
        }
    }

    pub fn duplicate_doc(&mut self, id: &str) {
        if let Ok(row) = self.db.get_doc(id) {
            let new_id = uuid::Uuid::new_v4().to_string();
            let doc: Document = serde_json::from_str(&row.data).unwrap_or(Document { subtitle: String::new(), cards: vec![], visual_style: "illustration".into() });
            let meta = serde_json::json!({"card_count": doc.cards.len()});
            if let Ok(new_row) = self.db.insert_doc(&new_id, &format!("{} (copy)", row.title), &row.kind, &row.theme, &doc, &meta) {
                self.refresh_docs();
                self.open_doc(&new_row.id);
            }
        }
    }
}

pub struct TemplateDef {
    pub id: &'static str,
    pub title: &'static str,
    pub kind: &'static str,
    pub theme: &'static str,
    pub desc: &'static str,
    pub cards: serde_json::Value,
}

pub fn template_defs() -> Vec<TemplateDef> {
    vec![
        TemplateDef { id: "pitch", title: "Startup Pitch Deck", kind: "presentation", theme: "midnight",
            desc: "Problem → solution → traction → ask, in 6 punchy slides.",
            cards: serde_json::json!([
                {"layout":"cover","blocks":[{"type":"heading","text":"Your Startup","level":1},{"type":"paragraph","md":"One line that makes investors lean in."}]},
                {"layout":"bullets","blocks":[{"type":"heading","text":"The Problem","level":2},{"type":"bullets","items":["Who hurts today, and how much","Why existing tools fail","The moment it became obvious"]}]},
                {"layout":"title-body","blocks":[{"type":"heading","text":"Our Solution","level":2},{"type":"paragraph","md":"What you build and why it wins."}]},
                {"layout":"stats","blocks":[{"type":"heading","text":"Traction","level":2},{"type":"stats","items":[{"value":"10k","label":"weekly active users"},{"value":"32%","label":"month-over-month growth"}]}]},
                {"layout":"two-col","blocks":[{"type":"heading","text":"Team & Roadmap","level":2},{"type":"bullets","items":["Founders with unfair advantages","Next 2 quarters, concretely"]}]},
                {"layout":"statement","blocks":[{"type":"heading","text":"The Ask","level":2},{"type":"paragraph","md":"**$500k** to reach the next milestone in 12 months."}]}
            ]) },
        TemplateDef { id: "report", title: "Quarterly Report", kind: "presentation", theme: "graphite",
            desc: "Numbers-first business review with KPI cards.",
            cards: serde_json::json!([
                {"layout":"cover","blocks":[{"type":"heading","text":"Q3 Business Review","level":1}]},
                {"layout":"stats","blocks":[{"type":"heading","text":"Headline Numbers","level":2},{"type":"stats","items":[{"value":"$4.2M","label":"revenue"},{"value":"18%","label":"margin"},{"value":"97%","label":"retention"}]}]},
                {"layout":"bullets","blocks":[{"type":"heading","text":"Wins & Misses","level":2},{"type":"bullets","items":["What went right","What slipped and why"]}]},
                {"layout":"title-body","blocks":[{"type":"heading","text":"Next Quarter","level":2},{"type":"bullets","items":["Top 3 priorities"]}]}
            ]) },
        TemplateDef { id: "howto", title: "How-To Guide", kind: "document", theme: "botanical",
            desc: "Step-by-step tutorial as a readable document.",
            cards: serde_json::json!([
                {"layout":"title-body","blocks":[{"type":"heading","text":"Getting Started","level":2},{"type":"paragraph","md":"What the reader will achieve."},{"type":"numbered","items":["Prepare the prerequisites","Follow the steps","Verify the result"]}]},
                {"layout":"title-body","blocks":[{"type":"heading","text":"Step 1 — Prepare","level":2},{"type":"paragraph","md":"Exact instructions with a callout for gotchas."},{"type":"callout","variant":"tip","md":"Tip: save yourself an hour by doing X first."}]},
                {"layout":"title-body","blocks":[{"type":"heading","text":"Step 2 — Do the thing","level":2},{"type":"paragraph","md":"The core instructions."}]},
                {"layout":"title-body","blocks":[{"type":"heading","text":"Troubleshooting","level":2},{"type":"bullets","items":["Symptom → cause → fix"]}]}
            ]) },
        TemplateDef { id: "landing", title: "Product Landing Page", kind: "webpage", theme: "sunset",
            desc: "Hero, features, social proof and CTA — as a shareable page.",
            cards: serde_json::json!([
                {"layout":"cover","blocks":[{"type":"heading","text":"Meet the Product","level":1},{"type":"paragraph","md":"A one-sentence promise your customer instantly gets."}]},
                {"layout":"bullets","blocks":[{"type":"heading","text":"Why teams switch","level":2},{"type":"bullets","items":["Benefit one","Benefit two","Benefit three"]}]},
                {"layout":"quote","blocks":[{"type":"quote","text":"It paid for itself in the first week.","attribution":"A happy customer"}]},
                {"layout":"statement","blocks":[{"type":"paragraph","md":"**Ready to try it?** Sign up in 30 seconds."}]}
            ]) },
        TemplateDef { id: "lecture", title: "Lecture Notes", kind: "document", theme: "notebook",
            desc: "Structured study notes with definitions and takeaways.",
            cards: serde_json::json!([
                {"layout":"title-body","blocks":[{"type":"heading","text":"Key Concepts","level":2},{"type":"bullets","items":["Definition 1","Definition 2"]}]},
                {"layout":"title-body","blocks":[{"type":"heading","text":"Worked Example","level":2},{"type":"paragraph","md":"Walk through the example slowly."}]},
                {"layout":"title-body","blocks":[{"type":"heading","text":"Takeaways","level":2},{"type":"numbered","items":["Takeaway one","Takeaway two"]}]}
            ]) },
        TemplateDef { id: "listicle", title: "Top-10 List", kind: "webpage", theme: "aurora",
            desc: "Ranked listicle layout for shareable web content.",
            cards: serde_json::json!([
                {"layout":"cover","blocks":[{"type":"heading","text":"Top 10 Reasons…","level":1}]},
                {"layout":"bullets","blocks":[{"type":"heading","text":"10. The honorable mention","level":2},{"type":"paragraph","md":"Why it almost made the top."}]},
                {"layout":"title-body","blocks":[{"type":"heading","text":"1. The winner","level":2},{"type":"paragraph","md":"The reason everything above exists."}]}
            ]) },
    ]
}

impl GammaApp {
    pub fn use_template(&mut self, t: &TemplateDef) {
        let id = uuid::Uuid::new_v4().to_string();
        let doc = Document { subtitle: String::new(), cards: vec![], visual_style: "illustration".into() };
        let meta = serde_json::json!({"card_count": 0});
        if let Ok(row) = self.db.insert_doc(&id, t.title, t.kind, t.theme, &doc, &meta) {
            let mut doc = Document { subtitle: String::new(), cards: vec![], visual_style: "illustration".into() };
            if let Some(arr) = t.cards.as_array() {
                for c in arr {
                    let mut card = Document::new_card(&uuid::Uuid::new_v4().to_string());
                    card.layout = c["layout"].as_str().unwrap_or("title-body").to_string();
                    card.blocks = serde_json::from_value(c["blocks"].clone()).unwrap_or_default();
                    doc.cards.push(card);
                }
            }
            self.document = doc;
            self.current_id = Some(row.id.clone());
            self.current_title = t.title.to_string();
            self.current_kind = t.kind.to_string();
            self.current_theme = t.theme.to_string();
            self.theme_id = t.theme.to_string();
            self.view = View::Editor;
            self.save_now();
        }
    }
}
