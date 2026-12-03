//! Native card editor.

use crate::native::state::{GammaApp, Panel, View};
use crate::native::{theme, widgets};
use eframe::egui;
use egui::{Color32, RichText};
use gammalocal_lib::models::{Block, Card, Document};

impl GammaApp {
    pub fn editor_ui(&mut self, ctx: &egui::Context) {
        if self.view != View::Editor {
            return;
        }
        let Some(_id) = self.current_id.clone() else {
            self.view = View::Dashboard;
            return;
        };

        let panel = self.panel;
        egui::TopBottomPanel::top("editor_top").show(ctx, |ui| {
            self.top_bar(ui, true);
            ui.horizontal(|ui| {
                let title_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.current_title)
                        .font(egui::TextStyle::Heading)
                        .desired_width(420.0),
                );
                if title_resp.changed() {
                    self.mark_dirty();
                }
                ui.label(RichText::new(&self.save_state).size(11.0).color(Color32::from_rgb(154, 163, 189)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::primary_button(ui, "+ Card") {
                        self.add_card("title-body");
                    }
                    if widgets::secondary_button(ui, "▶ Present") {
                        self.present_index = 0;
                        self.view = View::Present;
                    }
                    if widgets::secondary_button(ui, "🔗 Share") {
                        self.panel = Panel::Share;
                    }
                    if widgets::secondary_button(ui, "⬇ Export") {
                        self.panel = Panel::Export;
                    }
                    if widgets::secondary_button(ui, "🎨 Theme") {
                        self.panel = Panel::Theme;
                    }
                    if widgets::secondary_button(ui, "✨ AI") {
                        self.panel = Panel::Ai;
                    }
                    if widgets::secondary_button(ui, "↶") {
                        self.undo();
                    }
                    if widgets::secondary_button(ui, "↷") {
                        self.redo();
                    }
                });
            });
        });

        if panel != Panel::None {
            egui::SidePanel::right("right_panel")
                .resizable(false)
                .default_width(350.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (p, label) in [
                            (Panel::Ai, "AI Chat"),
                            (Panel::Theme, "Theme"),
                            (Panel::Export, "Export"),
                            (Panel::Share, "Share"),
                            (Panel::Analytics, "Analytics"),
                        ] {
                            let selected = self.panel == p;
                            if ui.selectable_label(selected, label).clicked() {
                                self.panel = p;
                                if p == Panel::Analytics {
                                    self.refresh_analytics();
                                }
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                self.panel = Panel::None;
                            }
                        });
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        match self.panel {
                            Panel::Ai => self.ai_panel(ui),
                            Panel::Theme => self.theme_panel(ui),
                            Panel::Export => self.export_panel(ui),
                            Panel::Share => self.share_panel(ui),
                            Panel::Analytics => self.analytics_panel(ui),
                            Panel::None => {}
                        }
                    });
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().id_salt("canvas").show(ui, |ui| {
                ui.add_space(18.0);
                ui.vertical_centered(|ui| {
                    ui.set_max_width(880.0);

                    // "Continue half-baked draft" banner — shown when the open
                    // document is empty, has placeholder cards, or is very short.
                    if self.continue_target_id.is_some() {
                        let banner = egui::Frame::new()
                            .fill(egui::Color32::from_rgb(45, 35, 90))
                            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(109, 94, 242)))
                            .corner_radius(egui::CornerRadius::same(14))
                            .inner_margin(egui::Margin::symmetric(18, 14))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("✨").size(20.0));
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new("This draft is ready to grow").strong().color(egui::Color32::from_rgb(238, 241, 250)));
                                        ui.label(egui::RichText::new("Let AI add new cards that build on what's already here.").size(12.0).color(egui::Color32::from_rgb(185, 177, 255)));
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if widgets::primary_button(ui, "Continue this draft") {
                                            self.show_continue = true;
                                        }
                                    });
                                });
                            });
                        let _ = banner;
                        ui.add_space(18.0);
                    }

                    let mut idx = 0;
                    let card_count = self.document.cards.len();
                    while idx < self.document.cards.len() {
                        if insert_row(ui, idx) {
                            self.add_card_at(idx);
                        }
                        let card = self.document.cards[idx].clone();
                        self.render_card(ui, idx, &card);
                        idx += 1;
                    }
                    if insert_row(ui, card_count) {
                        self.add_card("title-body");
                    }
                    ui.add_space(40.0);
                });
            });
        });

        // Modal overlays
        self.modals_ui(ctx);
    }

    fn add_card_at(&mut self, idx: usize) {
        self.snapshot();
        self.document.cards.insert(idx, Document::new_card(&uuid::Uuid::new_v4().to_string()));
        self.mark_dirty();
    }

    fn render_card(&mut self, ui: &mut egui::Ui, idx: usize, card: &Card) {
        let theme = gammalocal_lib::themes::theme_or_default(&self.theme_id);
        let surface = theme::color(theme.colors.surface);
        let text_c = theme::color(theme.colors.text);
        let muted = theme::color(theme.colors.muted);
        let accent = theme::color(theme.colors.accent1);

        widgets::themed_card_frame(surface).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("CARD {}", idx + 1)).size(10.0).color(muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("✕").on_hover_text("Delete card").clicked() {
                        self.snapshot();
                        self.document.cards.remove(idx);
                        self.mark_dirty();
                    }
                    if ui.small_button("⧉").on_hover_text("Duplicate card").clicked() {
                        self.snapshot();
                        let mut copy = self.document.cards[idx].clone();
                        copy.id = uuid::Uuid::new_v4().to_string();
                        self.document.cards.insert(idx + 1, copy);
                        self.mark_dirty();
                    }
                    if ui.small_button("↓").on_hover_text("Move down").clicked() && idx + 1 < self.document.cards.len() {
                        self.snapshot();
                        self.document.cards.swap(idx, idx + 1);
                        self.mark_dirty();
                    }
                    if ui.small_button("↑").on_hover_text("Move up").clicked() && idx > 0 {
                        self.snapshot();
                        self.document.cards.swap(idx, idx - 1);
                        self.mark_dirty();
                    }
                    let mut layout = card.layout.clone();
                    egui::ComboBox::from_id_salt(format!("layout-{idx}"))
                        .selected_text(layout.clone())
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for l in gammalocal_lib::models::LAYOUTS {
                                ui.selectable_value(&mut layout, l.to_string(), l.to_string());
                            }
                        });
                    if layout != card.layout {
                        self.snapshot();
                        self.document.cards[idx].layout = layout;
                        self.mark_dirty();
                    }
                });
            });
            ui.add_space(10.0);

            let first_heading = card.blocks.iter().position(|b| matches!(b, Block::Heading { .. }));
            let mut editing_first_heading = false;
            if let Some(hidx) = first_heading {
                let mut text = match &card.blocks[hidx] {
                    Block::Heading { text, .. } => text.clone(),
                    _ => String::new(),
                };
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut text)
                        .font(egui::TextStyle::Name("card-title".into()))
                        .text_color(text_c)
                        .desired_width(f32::INFINITY),
                );
                if resp.changed() {
                    if let Block::Heading { text: t, .. } = &mut self.document.cards[idx].blocks[hidx] {
                        *t = text;
                    }
                    editing_first_heading = true;
                    self.mark_dirty();
                }
            }
            ui.add_space(6.0);

            // Body blocks
            let mut block_idx = 0;
            while block_idx < self.document.cards[idx].blocks.len() {
                if editing_first_heading && Some(block_idx) == first_heading {
                    block_idx += 1;
                    continue;
                }
                let block = self.document.cards[idx].blocks[block_idx].clone();
                self.render_block(ui, idx, block_idx, &block, text_c, muted, accent);
                block_idx += 1;
            }

            // Visual preview / generation progress
            if self.generating && idx == self.gen_card_texts.len().saturating_sub(1) {
                let text = self.gen_card_texts.get(idx).cloned().unwrap_or_default();
                if !text.is_empty() {
                    ui.add_space(8.0);
                    ui.label(RichText::new(text).color(muted).italics());
                }
            }
            if let Some(visual) = &card.visual {
                ui.add_space(12.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 200.0), egui::Sense::hover());
                let seed = visual.len() as u64;
                widgets::svg_preview(ui, rect, seed, accent, theme::color(theme.colors.accent2), theme::color(theme.colors.accent3));
            } else if !card.visual.is_some() && !self.generating {
                ui.add_space(8.0);
                if widgets::ghost_button(ui, "✨ Generate illustration") {
                    self.generate_visual_for_card(idx);
                }
            }
            if let Some(Some(err)) = self.gen_card_errors.get(idx) {
                ui.colored_label(Color32::from_rgb(239, 106, 106), err);
            }

            // Add block row
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.small_button("+ Paragraph").clicked() {
                    self.snapshot();
                    self.document.cards[idx].blocks.push(Block::Paragraph { md: "New paragraph".into() });
                    self.mark_dirty();
                }
                if ui.small_button("+ Bullets").clicked() {
                    self.snapshot();
                    self.document.cards[idx].blocks.push(Block::Bullets { items: vec!["First point".into()] });
                    self.mark_dirty();
                }
                if ui.small_button("+ Stats").clicked() {
                    self.snapshot();
                    self.document.cards[idx].blocks.push(Block::Stats { items: vec![gammalocal_lib::models::StatItem { value: "42%".into(), label: "key metric".into() }] });
                    self.mark_dirty();
                }
                if ui.small_button("+ Quote").clicked() {
                    self.snapshot();
                    self.document.cards[idx].blocks.push(Block::Quote { text: "A memorable quote".into(), attribution: String::new() });
                    self.mark_dirty();
                }
                if ui.small_button("+ Code").clicked() {
                    self.snapshot();
                    self.document.cards[idx].blocks.push(Block::Code { lang: "text".into(), code: "// code here".into() });
                    self.mark_dirty();
                }
                if ui.small_button("+ Divider").clicked() {
                    self.snapshot();
                    self.document.cards[idx].blocks.push(Block::Divider);
                    self.mark_dirty();
                }
            });
        });
    }

    fn render_block(&mut self, ui: &mut egui::Ui, ci: usize, bi: usize, block: &Block, text_c: Color32, muted: Color32, accent: Color32) {
        let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 5));
        frame.show(ui, |ui| {
            ui.horizontal_top(|ui| {
                let mut delete = false;
                let mut up = false;
                let mut down = false;
                ui.vertical(|ui| {
                    ui.set_width(18.0);
                    if ui.small_button("✕").on_hover_text("Delete block").clicked() { delete = true; }
                    if ui.small_button("↑").clicked() { up = true; }
                    if ui.small_button("↓").clicked() { down = true; }
                });
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    self.render_block_body(ui, ci, bi, block, text_c, muted, accent);
                });
                let _ = (delete, up, down);
            });
            let mut action: Option<&str> = None;
            ui.horizontal(|ui| {
                if ui.small_button("✨ Rewrite").clicked() { action = Some("improve"); }
                if ui.small_button("↗ Expand").clicked() { action = Some("expand"); }
                if ui.small_button("↙ Shorten").clicked() { action = Some("shorten"); }
                if ui.small_button("↑").clicked() { action = Some("up"); }
                if ui.small_button("↓").clicked() { action = Some("down"); }
                if ui.small_button("✕").clicked() { action = Some("delete"); }
            });
            if let Some(a) = action {
                match a {
                    "delete" => {
                        self.snapshot();
                        if bi < self.document.cards[ci].blocks.len() {
                            self.document.cards[ci].blocks.remove(bi);
                        }
                        self.mark_dirty();
                    }
                    "up" if bi > 0 => {
                        self.snapshot();
                        self.document.cards[ci].blocks.swap(bi, bi - 1);
                        self.mark_dirty();
                    }
                    "down" if bi + 1 < self.document.cards[ci].blocks.len() => {
                        self.snapshot();
                        self.document.cards[ci].blocks.swap(bi, bi + 1);
                        self.mark_dirty();
                    }
                    "improve" | "expand" | "shorten" => {
                        self.rewrite_block(ci, bi, a);
                    }
                    _ => {}
                }
            }
        });
    }

    fn render_block_body(&mut self, ui: &mut egui::Ui, ci: usize, bi: usize, block: &Block, text_c: Color32, muted: Color32, accent: Color32) {
        match block {
            Block::Heading { text, level } => {
                let mut t = text.clone();
                let size = match level { 1 => 28.0, 2 => 21.0, _ => 17.0 };
                let resp = ui.add(egui::TextEdit::singleline(&mut t).font(egui::FontId::proportional(size)).text_color(if *level >= 3 { accent } else { text_c }).desired_width(f32::INFINITY));
                if resp.changed() {
                    if let Block::Heading { text: bt, .. } = &mut self.document.cards[ci].blocks[bi] { *bt = t; }
                    self.mark_dirty();
                }
            }
            Block::Paragraph { md } => {
                let mut t = md.clone();
                let resp = ui.add(egui::TextEdit::multiline(&mut t).desired_rows(2).desired_width(f32::INFINITY).text_color(text_c));
                if resp.changed() {
                    if let Block::Paragraph { md: bm } = &mut self.document.cards[ci].blocks[bi] { *bm = t; }
                    self.mark_dirty();
                }
            }
            Block::Bullets { items } => {
                for (k, item) in items.iter().enumerate() {
                    let mut t = item.clone();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("•").color(accent).size(16.0));
                        let resp = ui.add(egui::TextEdit::singleline(&mut t).desired_width(f32::INFINITY).text_color(text_c));
                        if resp.changed() {
                            if let Block::Bullets { items: bitems } = &mut self.document.cards[ci].blocks[bi] {
                                if let Some(x) = bitems.get_mut(k) { *x = t; }
                            }
                            self.mark_dirty();
                        }
                    });
                }
                if ui.small_button("+ item").clicked() {
                    self.snapshot();
                    if let Block::Bullets { items } = &mut self.document.cards[ci].blocks[bi] {
                        items.push("New point".into());
                    }
                    self.mark_dirty();
                }
            }
            Block::Numbered { items } => {
                for (k, item) in items.iter().enumerate() {
                    let mut t = item.clone();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}.", k + 1)).color(accent));
                        let resp = ui.add(egui::TextEdit::singleline(&mut t).desired_width(f32::INFINITY).text_color(text_c));
                        if resp.changed() {
                            if let Block::Numbered { items: bitems } = &mut self.document.cards[ci].blocks[bi] {
                                if let Some(x) = bitems.get_mut(k) { *x = t; }
                            }
                            self.mark_dirty();
                        }
                    });
                }
                if ui.small_button("+ step").clicked() {
                    self.snapshot();
                    if let Block::Numbered { items } = &mut self.document.cards[ci].blocks[bi] {
                        items.push("Next step".into());
                    }
                    self.mark_dirty();
                }
            }
            Block::Quote { text, attribution } => {
                let mut t = text.clone();
                let resp = ui.add(egui::TextEdit::multiline(&mut t).desired_rows(2).desired_width(f32::INFINITY).text_color(text_c));
                if resp.changed() {
                    if let Block::Quote { text: qt, .. } = &mut self.document.cards[ci].blocks[bi] { *qt = t; }
                    self.mark_dirty();
                }
                let mut a = attribution.clone();
                let resp = ui.add(egui::TextEdit::singleline(&mut a).hint_text("Attribution").desired_width(f32::INFINITY));
                if resp.changed() {
                    if let Block::Quote { attribution: qa, .. } = &mut self.document.cards[ci].blocks[bi] { *qa = a; }
                    self.mark_dirty();
                }
            }
            Block::Code { lang, code } => {
                ui.label(RichText::new(lang).size(10.0).color(muted));
                let mut c = code.clone();
                let resp = ui.add(egui::TextEdit::multiline(&mut c).font(egui::TextStyle::Monospace).desired_rows(4).desired_width(f32::INFINITY));
                if resp.changed() {
                    if let Block::Code { code: bc, .. } = &mut self.document.cards[ci].blocks[bi] { *bc = c; }
                    self.mark_dirty();
                }
            }
            Block::Callout { variant, md } => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(variant.to_uppercase()).size(10.0).color(accent));
                    let mut t = md.clone();
                    let resp = ui.add(egui::TextEdit::multiline(&mut t).desired_rows(2).desired_width(f32::INFINITY).text_color(text_c));
                    if resp.changed() {
                        if let Block::Callout { md: bm, .. } = &mut self.document.cards[ci].blocks[bi] { *bm = t; }
                        self.mark_dirty();
                    }
                });
            }
            Block::Stats { items } => {
                ui.horizontal_wrapped(|ui| {
                    for (k, s) in items.iter().enumerate() {
                        let mut v = s.value.clone();
                        let mut l = s.label.clone();
                        ui.vertical(|ui| {
                            let r1 = ui.add(egui::TextEdit::singleline(&mut v).font(egui::FontId::proportional(22.0)).text_color(accent).desired_width(120.0));
                            let r2 = ui.add(egui::TextEdit::singleline(&mut l).desired_width(120.0));
                            if r1.changed() || r2.changed() {
                                if let Block::Stats { items: sitems } = &mut self.document.cards[ci].blocks[bi] {
                                    if let Some(item) = sitems.get_mut(k) { item.value = v; item.label = l; }
                                }
                                self.mark_dirty();
                            }
                        });
                        ui.add_space(10.0);
                    }
                });
                if ui.small_button("+ stat").clicked() {
                    self.snapshot();
                    if let Block::Stats { items } = &mut self.document.cards[ci].blocks[bi] {
                        items.push(gammalocal_lib::models::StatItem { value: "0".into(), label: "label".into() });
                    }
                    self.mark_dirty();
                }
            }
            Block::Image { alt, caption, .. } => {
                let mut a = alt.clone();
                let resp = ui.add(egui::TextEdit::singleline(&mut a).hint_text("Image alt text").desired_width(f32::INFINITY));
                if resp.changed() {
                    if let Block::Image { alt: ia, .. } = &mut self.document.cards[ci].blocks[bi] { *ia = a; }
                    self.mark_dirty();
                }
                let mut c = caption.clone();
                let resp = ui.add(egui::TextEdit::singleline(&mut c).hint_text("Caption").desired_width(f32::INFINITY));
                if resp.changed() {
                    if let Block::Image { caption: ic, .. } = &mut self.document.cards[ci].blocks[bi] { *ic = c; }
                    self.mark_dirty();
                }
            }
            Block::Divider => {
                ui.separator();
            }
        }
    }

    pub fn present_ui(&mut self, ctx: &egui::Context) {
        let cards = self.document.cards.clone();
        if cards.is_empty() {
            self.view = View::Editor;
            return;
        }
        if self.present_index >= cards.len() {
            self.present_index = cards.len() - 1;
        }
        let theme = gammalocal_lib::themes::theme_or_default(&self.theme_id);
        let surface = theme::color(theme.colors.surface);
        let text_c = theme::color(theme.colors.text);
        let muted = theme::color(theme.colors.muted);
        let accent = theme::color(theme.colors.accent1);

        egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::BLACK)).show(ctx, |ui| {
            let avail = ui.available_size();
            let card_w = (avail.x * 0.88).min(1400.0);
            let card_h = card_w * 9.0 / 16.0;
            let top = (avail.y - card_h) / 2.0;
            ui.add_space(top.max(10.0));
            ui.vertical_centered(|ui| {
                egui::Frame::new()
                    .fill(surface)
                    .corner_radius(egui::CornerRadius::same(20))
                    .inner_margin(egui::Margin::same(54))
                    .show(ui, |ui| {
                        ui.set_width(card_w);
                        ui.set_min_height(card_h);
                        ui.vertical_centered(|ui| {
                            let card = &cards[self.present_index];
                            let mut shown_title = false;
                            if self.present_index == 0 {
                                let title = card.blocks.iter().find_map(|b| match b {
                                    Block::Heading { text, .. } => Some(text.clone()),
                                    _ => None,
                                }).unwrap_or_else(|| self.current_title.clone());
                                ui.label(RichText::new(title).size(44.0).strong().color(text_c));
                                if !self.document.subtitle.is_empty() {
                                    ui.label(RichText::new(&self.document.subtitle).size(20.0).color(muted));
                                }
                                shown_title = true;
                            }
                            for b in &card.blocks {
                                match b {
                                    Block::Heading { text, .. } if self.present_index == 0 && shown_title && text == &Self::card_title(card) => {}
                                    Block::Heading { text, level } => {
                                        let size = match level { 1 => 36.0, 2 => 28.0, _ => 22.0 };
                                        ui.label(RichText::new(text).size(size).strong().color(accent));
                                    }
                                    Block::Paragraph { md } => {
                                        ui.label(RichText::new(strip_md(md)).size(20.0).color(text_c));
                                    }
                                    Block::Bullets { items } => {
                                        for it in items {
                                            ui.label(RichText::new(format!("•  {}", strip_md(it))).size(19.0).color(text_c));
                                        }
                                    }
                                    Block::Numbered { items } => {
                                        for (n, it) in items.iter().enumerate() {
                                            ui.label(RichText::new(format!("{}.  {}", n + 1, strip_md(it))).size(19.0).color(text_c));
                                        }
                                    }
                                    Block::Quote { text, attribution } => {
                                        ui.label(RichText::new(format!("“{text}”")).size(22.0).italics().color(text_c));
                                        if !attribution.is_empty() {
                                            ui.label(RichText::new(format!("— {attribution}")).size(15.0).color(muted));
                                        }
                                    }
                                    Block::Callout { md, .. } => {
                                        ui.label(RichText::new(strip_md(md)).size(18.0).color(text_c));
                                    }
                                    Block::Stats { items } => {
                                        ui.horizontal_wrapped(|ui| {
                                            for s in items {
                                                widgets::stat_box(ui, &s.value, &s.label, accent);
                                                ui.add_space(12.0);
                                            }
                                        });
                                    }
                                    Block::Code { code, .. } => {
                                        ui.label(RichText::new(code).monospace().size(16.0).color(text_c));
                                    }
                                    Block::Image { .. } | Block::Divider => {}
                                }
                                ui.add_space(8.0);
                            }
                        });
                    });
            });
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    if ui.button("←").clicked() { self.present_index = self.present_index.saturating_sub(1); }
                    ui.label(RichText::new(format!("{} / {}", self.present_index + 1, cards.len())).color(Color32::WHITE));
                    if ui.button("→").clicked() { self.present_index = (self.present_index + 1).min(cards.len() - 1); }
                    ui.add_space(20.0);
                    if ui.button("✕ Esc").clicked() { self.view = View::Editor; }
                });
            });
        });
    }
}

fn insert_row(ui: &mut egui::Ui, _idx: usize) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.add_space(ui.available_width() / 2.0 - 20.0);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(40.0, 18.0), egui::Sense::click());
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "+",
            egui::FontId::proportional(16.0),
            Color32::from_rgb(154, 163, 189),
        );
        if resp.clicked() { clicked = true; }
    });
    clicked
}

fn strip_md(s: &str) -> String {
    gammalocal_lib::models::strip_inline_md(s)
}
