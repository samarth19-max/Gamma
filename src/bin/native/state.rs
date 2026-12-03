//! Desktop application state — mirrors the browser app, but fully native.

use gammalocal_lib::config::Config;
use gammalocal_lib::db::Db;
use gammalocal_lib::llm::LlamaServer;
use gammalocal_lib::models::{Block, Card, Document};
use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::Semaphore;

pub enum AiMsg {
    Status(bool, String),
    OutlineDone(Result<serde_json::Value, String>),
    CardStart(usize, String),
    CardDelta(usize, String),
    CardDone(usize, String),
    VisualDone(usize),
    VisualFor(usize, String),
    CardError(usize, String),
    AllDone,
    RewriteDone(Result<String, String>, RewindTarget),
    ChatDelta(String),
    ChatDone,
    OpenDoc(String),
    Error(String),
}

#[derive(Clone, Copy)]
pub enum RewindTarget {
    Block(usize, usize), // card index, block index
}

pub struct ChatLine {
    pub role: String,
    pub text: String,
}

#[derive(Clone)]
pub struct DocMeta {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub theme: String,
    pub card_count: usize,
    pub share_enabled: bool,
    pub share_slug: Option<String>,
    pub updated_at: String,
}

#[derive(PartialEq, Clone, Copy)]
pub enum View {
    Dashboard,
    Editor,
    Present,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Panel {
    None,
    Ai,
    Theme,
    Export,
    Share,
    Analytics,
}

pub struct GammaApp {
    pub cfg: Arc<Config>,
    pub db: Arc<Db>,
    pub llama: Arc<LlamaServer>,
    pub rt: Arc<Runtime>,
    pub ai_sem: Arc<Semaphore>,
    pub tx: UnboundedSender<AiMsg>,
    pub rx: UnboundedReceiver<AiMsg>,

    pub view: View,
    pub docs: Vec<DocMeta>,
    pub filter_kind: String,
    pub filter_query: String,
    pub current_id: Option<String>,
    pub current_title: String,
    pub current_kind: String,
    pub current_theme: String,
    pub document: Document,
    pub theme_id: String,
    pub panel: Panel,
    pub ai_ready: bool,
    pub ai_model: String,
    pub status_line: String,
    pub save_state: String,
    pub save_dirty_since: Option<std::time::Instant>,

    // generation wizard
    pub gen_prompt: String,
    pub gen_kind: String,
    pub gen_count: usize,
    pub gen_tone: String,
    pub gen_audience: String,
    pub gen_theme: String,
    pub gen_visuals: bool,
    pub show_create: bool,
    pub create_tab: usize,
    pub import_path: String,
    pub import_url: String,

    // outline review
    pub outline: Option<serde_json::Value>,
    pub outline_cards: Vec<OutlineEdit>,

    // generation progress
    pub generating: bool,
    pub gen_base_index: usize,
    pub gen_card_texts: Vec<String>,
    pub gen_card_visuals: Vec<Option<String>>,
    pub gen_card_errors: Vec<Option<String>>,
    pub gen_tone_used: String,
    pub gen_visuals_used: bool,

    // chat
    pub chat: Vec<ChatLine>,
    pub chat_input: String,
    pub chat_busy: bool,

    // present
    pub present_index: usize,

    // theme picker
    pub show_theme_picker: bool,

    // "Continue half-baked document" workflow
    pub continue_prompt: String,
    pub continue_card_count: usize,
    pub show_continue: bool,
    pub continue_target_id: Option<String>,
    pub continue_generating: bool,
    pub continue_cards: Vec<OutlineEdit>,

    // share / analytics
    pub share_slug: Option<String>,
    pub share_enabled: bool,
    pub analytics: Option<serde_json::Value>,

    // undo
    pub undo_stack: Vec<String>,
    pub redo_stack: Vec<String>,
    pub last_edit: std::time::Instant,
    pub selftest_failures: Vec<String>,
}

#[derive(Clone)]
pub struct OutlineEdit {
    pub title: String,
    pub points: Vec<String>,
    pub layout: String,
    pub visual: String,
}

impl GammaApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let cfg = Arc::new(Config::load());
        Self::new_with(cfg, true)
    }

    /// Constructor with an explicit config and control over whether to start
    /// llama-server in the background (disabled for headless selftests).
    pub fn new_with(cfg: Arc<Config>, start_llm: bool) -> Self {
        let db = Arc::new(Db::open(&cfg.db_path).expect("open database"));
        let rt = Arc::new(tokio::runtime::Runtime::new().expect("tokio runtime"));
        let llama = Arc::new(LlamaServer::new(&cfg));
        let ai_sem = Arc::new(Semaphore::new(1));
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();

        // Start llama-server in the background; the UI updates via AiMsg::Status.
        if start_llm {
            let llama = llama.clone();
            let rt = rt.clone();
            let tx = tx.clone();
            rt.spawn(async move {
                match llama.ensure_started().await {
                    Ok(()) => {
                        let model = llama.model_display().to_string();
                        let _ = tx.send(AiMsg::Status(true, model));
                    }
                    Err(e) => {
                        let _ = tx.send(AiMsg::Status(false, e.to_string()));
                    }
                }
            });
        }

        let docs = load_docs(&db);

        let app = GammaApp {
            cfg,
            db,
            llama,
            rt,
            ai_sem,
            tx,
            rx,
            view: View::Dashboard,
            docs,
            filter_kind: "all".into(),
            filter_query: String::new(),
            current_id: None,
            current_title: String::new(),
            current_kind: "presentation".into(),
            current_theme: "aurora".into(),
            document: Document { subtitle: String::new(), cards: vec![], visual_style: "illustration".into() },
            theme_id: "aurora".into(),
            panel: Panel::None,
            ai_ready: false,
            ai_model: String::new(),
            status_line: String::new(),
            save_state: "Saved".into(),
            save_dirty_since: None,
            gen_prompt: String::new(),
            gen_kind: "presentation".into(),
            gen_count: 8,
            gen_tone: "professional".into(),
            gen_audience: String::new(),
            gen_theme: "aurora".into(),
            gen_visuals: true,
            show_create: false,
            create_tab: 0,
            import_path: String::new(),
            import_url: String::new(),
            outline: None,
            outline_cards: vec![],
            generating: false,
            gen_base_index: 0,
            gen_card_texts: vec![],
            gen_card_visuals: vec![],
            gen_card_errors: vec![],
            gen_tone_used: "professional".into(),
            gen_visuals_used: true,
            chat: vec![],
            chat_input: String::new(),
            chat_busy: false,
            present_index: 0,
            show_theme_picker: false,
            continue_prompt: String::new(),
            continue_card_count: 6,
            show_continue: false,
            continue_target_id: None,
            continue_generating: false,
            continue_cards: vec![],
            share_slug: None,
            share_enabled: false,
            analytics: None,
            undo_stack: vec![],
            redo_stack: vec![],
            last_edit: std::time::Instant::now(),
            selftest_failures: vec![],
        };
        let _ = docs;
        app
    }

    pub fn open_doc(&mut self, id: &str) {
        if let Ok(row) = self.db.get_doc(id) {
            self.current_id = Some(row.id.clone());
            self.current_title = row.title;
            self.current_kind = row.kind;
            self.current_theme = row.theme;
            self.theme_id = self.current_theme.clone();
            self.document = serde_json::from_str(&row.data).unwrap_or(Document {
                subtitle: String::new(),
                cards: vec![],
                visual_style: "illustration".into(),
            });
            self.share_slug = row.share_slug;
            self.share_enabled = row.share_enabled;
            self.chat.clear();
            self.undo_stack.clear();
            self.redo_stack.clear();
            self.view = View::Editor;
            self.save_state = "Saved".into();
            self.save_dirty_since = None;
            // Show the "continue this draft" banner when the document looks
            // half-finished: no cards, empty placeholder cards, or <3 cards.
            let has_empty_cards = self.document.cards.iter().any(|c| c.blocks.is_empty());
            if self.document.cards.is_empty() || has_empty_cards || self.document.cards.len() < 3 {
                self.continue_target_id = Some(id.to_string());
                self.continue_prompt = format!("Continue drafting \"{}\"", self.current_title);
                self.continue_card_count = (6usize.saturating_sub(self.document.cards.len())).max(2);
            } else {
                self.continue_target_id = None;
            }
        }
    }

    /// Start the "continue half-baked document" flow. Builds an outline that
    /// takes the existing cards into account, then appends generated cards.
    pub fn start_continue_outline(&mut self) {
        let Some(target_id) = self.continue_target_id.clone() else { return };
        if self.continue_prompt.trim().len() < 3 {
            self.toast("Tell me what to add first.");
            return;
        }
        let existing_titles: Vec<String> = self.document.cards.iter().map(Self::card_title).collect();
        let existing_summary = self.document.cards.iter()
            .map(|c| format!("- {}: {}", Self::card_title(c), Self::card_summary(c)))
            .collect::<Vec<_>>().join("\n");
        let prompt = format!(
            "{}\n\nExisting cards already in the document (do not repeat them):\n{}\n\nContinue the document with new cards that build on what exists.",
            self.continue_prompt, existing_summary
        );
        let kind = self.current_kind.clone();
        let count = self.continue_card_count;
        let tone = self.gen_tone.clone();
        let theme_id = self.current_theme.clone();
        let title = self.current_title.clone();
        let llama = self.llama.clone();
        let db = self.db.clone();
        let tx = self.tx.clone();
        let rt = self.rt.clone();
        let sem = self.ai_sem.clone();
        self.status_line = "Designing the continuation…".into();
        self.show_continue = false;
        self.generating = true;
        self.gen_card_texts.clear();
        self.gen_card_visuals.clear();
        self.gen_card_errors.clear();
        rt.spawn(async move {
            let _permit = match sem.acquire().await {
                Ok(p) => p,
                Err(_) => {
                    let _ = tx.send(AiMsg::Error("AI is busy".into()));
                    return;
                }
            };
            let theme = gammalocal_lib::themes::theme_or_default(&theme_id);
            let (msgs, opts) = gammalocal_lib::prompts::outline(&prompt, &kind, count, &tone, "", theme.name);
            let result: Result<serde_json::Value, String> = async {
                let parsed: serde_json::Value = gammalocal_lib::llm::chat_json(llama, msgs, opts).await.map_err(|e| e.to_string())?;
                let doc = Document { subtitle: String::new(), cards: vec![], visual_style: "illustration".into() };
                let meta = serde_json::json!({"continuation_of": target_id});
                let new_id = uuid::Uuid::new_v4().to_string();
                let title = format!("{} (continued)", title);
                db.insert_doc(&new_id, &title, &kind, &theme_id, &doc, &meta).map_err(|e| e.to_string())?;
                Ok(serde_json::json!({
                    "doc_id": new_id,
                    "title": title,
                    "theme": theme_id,
                    "cards": parsed["cards"],
                    "continue_target": target_id,
                    "existing_titles": existing_titles,
                }))
            }.await;
            match result {
                Ok(v) => { let _ = tx.send(AiMsg::OutlineDone(Ok(v))); }
                Err(e) => { let _ = tx.send(AiMsg::OutlineDone(Err(e))); }
            }
        });
    }

    pub fn save_now(&mut self) {
        let Some(id) = self.current_id.clone() else { return };
        // keep card count meta fresh
        let mut meta = serde_json::json!({});
        if let Ok(row) = self.db.get_doc(&id) {
            meta = serde_json::from_str(&row.meta).unwrap_or(serde_json::json!({}));
        }
        meta["card_count"] = serde_json::json!(self.document.cards.len());
        let patch = gammalocal_lib::db::DocPatch {
            title: Some(self.current_title.clone()),
            kind: None,
            theme: Some(self.current_theme.clone()),
            data: Some(self.document.clone()),
            meta: Some(meta),
        };
        match self.db.update_doc(&id, &patch) {
            Ok(_) => {
                self.save_state = "Saved".into();
                self.save_dirty_since = None;
                self.refresh_docs();
            }
            Err(e) => {
                self.save_state = format!("Save failed: {e}");
            }
        }
    }

    pub fn mark_dirty(&mut self) {
        self.save_state = "Saving…".into();
        self.save_dirty_since = Some(std::time::Instant::now());
        self.last_edit = std::time::Instant::now();
    }

    pub fn maybe_autosave(&mut self) {
        if let Some(t) = self.save_dirty_since {
            if t.elapsed() > std::time::Duration::from_millis(800) {
                self.save_now();
            }
        }
    }

    pub fn refresh_docs(&mut self) {
        self.docs = load_docs(&self.db);
    }

    pub fn snapshot(&mut self) {
        self.undo_stack.push(serde_json::to_string(&self.document).unwrap_or_default());
        if self.undo_stack.len() > 60 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.last_edit = std::time::Instant::now();
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(serde_json::to_string(&self.document).unwrap_or_default());
            if let Ok(doc) = serde_json::from_str(&prev) {
                self.document = doc;
                self.mark_dirty();
            }
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(serde_json::to_string(&self.document).unwrap_or_default());
            if let Ok(doc) = serde_json::from_str(&next) {
                self.document = doc;
                self.mark_dirty();
            }
        }
    }

    pub fn add_card(&mut self, layout: &str) {
        self.snapshot();
        self.document.cards.push(Document::new_card(&uuid::Uuid::new_v4().to_string()));
        let idx = self.document.cards.len() - 1;
        self.document.cards[idx].layout = layout.to_string();
        self.mark_dirty();
    }

    pub fn card_title(card: &Card) -> String {
        card.blocks.iter().find_map(|b| match b {
            Block::Heading { text, .. } => Some(text.clone()),
            _ => None,
        }).unwrap_or_else(|| "Untitled card".into())
    }

    pub fn card_summary(card: &Card) -> String {
        let mut s = String::new();
        for b in &card.blocks {
            let t = match b {
                Block::Heading { .. } => continue,
                Block::Paragraph { md } => md.clone(),
                Block::Bullets { items } | Block::Numbered { items } => items.join(" · "),
                Block::Quote { text, .. } => text.clone(),
                Block::Code { code, .. } => code.clone(),
                Block::Callout { md, .. } => md.clone(),
                Block::Stats { items } => items.iter().map(|x| format!("{} {}", x.value, x.label)).collect::<Vec<_>>().join(" · "),
                Block::Image { alt, .. } => alt.clone(),
                Block::Divider => continue,
            };
            if !t.is_empty() {
                if !s.is_empty() { s.push_str(" · "); }
                s.push_str(&t);
                if s.len() > 160 { break; }
            }
        }
        s
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.status_line = msg.into();
        self.last_edit = std::time::Instant::now();
    }

    pub fn poll_ai(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                AiMsg::Status(ready, model) => {
                    self.ai_ready = ready;
                    self.ai_model = model;
                }
                AiMsg::OutlineDone(Ok(v)) => {
                    self.outline = Some(v.clone());
                    self.outline_cards = v["cards"].as_array().map(|arr| {
                        arr.iter().map(|c| OutlineEdit {
                            title: c["title"].as_str().unwrap_or("").to_string(),
                            points: c["points"].as_array().map(|p| p.iter().filter_map(|x| x.as_str()).map(String::from).collect()).unwrap_or_default(),
                            layout: c["layout"].as_str().unwrap_or("title-body").to_string(),
                            visual: c["visual"].as_str().unwrap_or("").to_string(),
                        }).collect()
                    }).unwrap_or_default();
                    let is_continuation = v["continue_target"].as_str().is_some();
                    let existing_cards = if is_continuation { self.document.cards.clone() } else { vec![] };
                    self.gen_theme = v["theme"].as_str().unwrap_or(&self.gen_theme).to_string();
                    self.current_id = v["doc_id"].as_str().map(String::from);
                    self.current_title = v["title"].as_str().unwrap_or("Untitled").to_string();
                    self.current_kind = self.gen_kind.clone();
                    self.current_theme = self.gen_theme.clone();
                    self.theme_id = self.gen_theme.clone();
                    self.document = Document {
                        subtitle: v["subtitle"].as_str().unwrap_or("").to_string(),
                        cards: existing_cards,
                        visual_style: "illustration".into(),
                    };
                    self.show_create = false;
                    self.generating = true;
                    self.gen_base_index = self.document.cards.len();
                    self.gen_card_texts = vec![String::new(); self.outline_cards.len()];
                    self.gen_card_visuals = vec![None; self.outline_cards.len()];
                    self.gen_card_errors = vec![None; self.outline_cards.len()];
                    self.gen_tone_used = self.gen_tone.clone();
                    self.gen_visuals_used = self.gen_visuals;
                    self.view = View::Editor;
                    self.refresh_docs();
                    start_card_generation(self);
                }
                AiMsg::OutlineDone(Err(e)) => {
                    self.toast(format!("Outline failed: {e}"));
                    self.generating = false;
                }
                AiMsg::CardStart(_, _) => {}
                AiMsg::CardDelta(i, delta) => {
                    if let Some(t) = self.gen_card_texts.get_mut(i) {
                        t.push_str(&delta);
                    }
                }
                AiMsg::CardDone(i, layout) => {
                    let text = self.gen_card_texts.get(i).cloned().unwrap_or_default();
                    let target = self.gen_base_index + i;
                    let mut card = Document::new_card(&uuid::Uuid::new_v4().to_string());
                    card.layout = layout;
                    card.blocks = gammalocal_lib::markdown::parse_document(text.trim());
                    if card.blocks.is_empty() {
                        card.blocks = vec![Block::Paragraph { md: text.trim().to_string() }];
                    }
                    while self.document.cards.len() <= target {
                        self.document.cards.push(Document::new_card(&uuid::Uuid::new_v4().to_string()));
                    }
                    self.document.cards[target] = card;
                    self.mark_dirty();
                }
                AiMsg::VisualDone(_) => {}
                AiMsg::VisualFor(i, svg) => {
                    if let Some(card) = self.document.cards.get_mut(self.gen_base_index + i) {
                        card.visual = Some(svg);
                        self.mark_dirty();
                    }
                }
                AiMsg::CardError(i, msg) => {
                    if let Some(e) = self.gen_card_errors.get_mut(i) {
                        *e = Some(msg);
                    }
                }
                AiMsg::AllDone => {
                    self.generating = false;
                    self.save_now();
                    self.toast("Draft generated");
                }
                AiMsg::Error(e) => {
                    self.toast(e);
                    self.generating = false;
                    self.chat_busy = false;
                }
                AiMsg::RewriteDone(Ok(text), target) => {
                    if let RewindTarget::Block(ci, bi) = target {
                        if let Some(card) = self.document.cards.get_mut(ci) {
                            if let Some(block) = card.blocks.get_mut(bi) {
                                match block {
                                    Block::Paragraph { md } => *md = text,
                                    Block::Heading { text: t, .. } => *t = text,
                                    Block::Quote { text: t, .. } => *t = text,
                                    Block::Callout { md, .. } => *md = text,
                                    Block::Code { code, .. } => *code = text,
                                    Block::Bullets { items } => *items = text.lines().map(|l| l.trim().trim_start_matches("- ").to_string()).filter(|l| !l.is_empty()).collect(),
                                    Block::Numbered { items } => *items = text.lines().map(|l| l.trim().trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ').to_string()).filter(|l| !l.is_empty()).collect(),
                                    _ => {}
                                }
                                self.mark_dirty();
                            }
                        }
                    }
                }
                AiMsg::RewriteDone(Err(e), _) => self.toast(format!("Rewrite failed: {e}")),
                AiMsg::ChatDelta(d) => {
                    if let Some(last) = self.chat.last_mut() {
                        if last.role == "assistant" {
                            last.text.push_str(&d);
                        }
                    }
                }
                AiMsg::ChatDone => { self.chat_busy = false; }
                AiMsg::OpenDoc(id) => {
                    self.refresh_docs();
                    self.open_doc(&id);
                    self.toast("Imported");
                }
            }
        }
    }
}

pub fn load_docs(db: &Db) -> Vec<DocMeta> {
    db.list_docs(false).unwrap_or_default().into_iter().map(|r| {
        let meta: serde_json::Value = serde_json::from_str(&r.meta).unwrap_or(serde_json::json!({}));
        DocMeta {
            id: r.id,
            title: r.title,
            kind: r.kind,
            theme: r.theme,
            card_count: meta["card_count"].as_u64().unwrap_or(0) as usize,
            share_enabled: r.share_enabled,
            share_slug: r.share_slug,
            updated_at: r.updated_at,
        }
    }).collect()
}

pub fn start_card_generation(app: &mut GammaApp) {
    if app.current_id.is_none() {
        app.generating = false;
        return;
    }
    let cards = app.outline_cards.clone();
    let kind = app.current_kind.clone();
    let tone = app.gen_tone_used.clone();
    let theme_id = app.current_theme.clone();
    let visuals = app.gen_visuals_used;
    let title = app.current_title.clone();
    let subtitle = app.document.subtitle.clone();
    let llama = app.llama.clone();
    let tx = app.tx.clone();
    let sem = app.ai_sem.clone();
    let rt = app.rt.clone();

    rt.spawn(async move {
        let _permit = match sem.acquire().await {
            Ok(p) => p,
            Err(_) => {
                let _ = tx.send(AiMsg::Error("AI is busy".into()));
                return;
            }
        };
        let theme = gammalocal_lib::themes::theme_or_default(&theme_id);
        let mut doc_cards: Vec<Card> = Vec::new();

        for (idx, oc) in cards.iter().enumerate() {
            let _ = tx.send(AiMsg::CardStart(idx, oc.title.clone()));
            let (msgs, opts) = gammalocal_lib::prompts::card_content(
                &kind,
                &tone,
                &title,
                &subtitle,
                &cards.iter().map(|c| c.title.clone()).collect::<Vec<_>>(),
                idx,
                &oc.title,
                &oc.points,
                &oc.visual,
                cards.len(),
            );
            use futures::StreamExt;
            let mut s = Box::pin(gammalocal_lib::llm::stream_chat(llama.clone(), msgs, opts));
            while let Some(item) = s.next().await {
                match item {
                    Ok(delta) => { let _ = tx.send(AiMsg::CardDelta(idx, delta)); }
                    Err(e) => {
                        let _ = tx.send(AiMsg::CardError(idx, e.to_string()));
                        break;
                    }
                }
            }
            let text = doc_text_for(idx, &cards);
            let _ = text; // text is assembled by the UI from deltas
            let mut card = Document::new_card(&uuid::Uuid::new_v4().to_string());
            card.layout = pick_layout(oc, idx);
            doc_cards.push(card);
            let _ = tx.send(AiMsg::CardDone(idx, doc_cards[idx].layout.clone()));

            if visuals {
                let query = if oc.visual.is_empty() { oc.title.clone() } else { oc.visual.clone() };
                let palette = format!("#{}, #{}, #{} and white/black at low opacity", theme.colors.accent1, theme.colors.accent2, theme.colors.accent3);
                let (msgs, opts) = gammalocal_lib::prompts::visual_svg(theme.name, &palette, &query, "illustration");
                let svg = match gammalocal_lib::llm::chat(llama.clone(), msgs, opts).await {
                    Ok(raw) => gammalocal_lib::svg_san::sanitize(&raw).ok(),
                    Err(_) => None,
                };
                let svg = svg.unwrap_or_else(|| {
                    let seed = query.bytes().map(|b| b as u64).fold(7u64, |a, b| a.wrapping_mul(31).wrapping_add(b));
                    gammalocal_lib::svg_san::fallback_svg(theme.colors.accent1, theme.colors.accent2, theme.colors.accent3, seed)
                });
                let _ = tx.send(AiMsg::VisualFor(idx, svg));
            }
        }
        let _ = tx.send(AiMsg::AllDone);
    });
}

fn doc_text_for(_idx: usize, _cards: &[OutlineEdit]) -> String {
    // UI owns streamed text; placeholder kept for clarity.
    String::new()
}

fn pick_layout(oc: &OutlineEdit, idx: usize) -> String {
    if gammalocal_lib::models::LAYOUTS.contains(&oc.layout.as_str()) {
        oc.layout.clone()
    } else if idx == 0 {
        "cover".into()
    } else {
        "title-body".into()
    }
}
