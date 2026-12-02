//! Prompt library for the local LLM. Written for small instruct models (3B–8B class):
//! short, explicit, schema-first, with tight output contracts.

use crate::llm::ChatMsg;

pub const SYSTEM: &str = "You are an expert presentation and document writer. You write clear, concrete, engaging content. Follow the requested output format EXACTLY. Never mention that you are an AI.";

fn kind_instructions(kind: &str) -> &'static str {
    match kind {
        "presentation" => "The result is a presentation: each card is a slide. Titles are short (max 8 words). Content is scannable — bullets, bold key stats, short paragraphs. No filler.",
        "document" => "The result is a long-form document: cards are sections with flowing paragraphs, headers and occasional lists. Prose should be substantive and well-structured.",
        "webpage" => "The result is a website page: cards are page sections with concise marketing copy, clear headings, bullets and a strong opening. Punchy, benefits-first.",
        _ => "",
    }
}

fn tone_instructions(tone: &str) -> String {
    match tone {
        "professional" => "Tone: professional, confident, precise.".into(),
        "casual" => "Tone: casual, friendly, plain language.".into(),
        "persuasive" => "Tone: persuasive and energetic; use strong verbs and benefit-led phrasing.".into(),
        "academic" => "Tone: academic and objective; define terms, avoid hype.".into(),
        "fun" => "Tone: playful and fun; light humor is welcome.".into(),
        other => format!("Tone: {other}."),
    }
}

/// Generate the outline (JSON mode). Returns (messages, options).
pub fn outline(prompt: &str, kind: &str, card_count: usize, tone: &str, audience: &str, theme_name: &str) -> (Vec<ChatMsg>, crate::llm::ChatOptions) {
    let kind_inst = kind_instructions(kind);
    let tone_inst = tone_instructions(tone);
    let audience_inst = if audience.trim().is_empty() {
        String::new()
    } else {
        format!("Target audience: {}.\n", audience.trim())
    };

    let sys = format!(
        "{SYSTEM}\n{kind_inst}\n{tone_inst}\n{audience_inst}\
You design an outline first. Respond with ONLY a JSON object in exactly this shape:\n\
{{\n  \"title\": \"document title (max 8 words)\",\n  \"subtitle\": \"one-sentence subtitle\",\n  \"cards\": [\n    {{\n      \"title\": \"card title (max 8 words)\",\n      \"points\": [\"key point 1 (one concise sentence)\", \"key point 2\", \"key point 3\"],\n      \"layout\": \"cover|bullets|two-col|stats|quote|statement\",\n      \"visual\": \"short description of an illustration that would accompany this card\"\n    }}\n  ]\n}}\n\
Rules:\n\
- The FIRST card must have layout \"cover\" and introduce the topic.\n\
- The LAST card is a closing card (summary, call-to-action, or next steps).\n\
- Produce exactly {card_count} cards.\n\
- Each card has 2 to 4 points.\n\
- \"layout\" must be one of the listed values; use \"stats\" at most twice, \"quote\" at most once, \"statement\" at most twice.\n\
- Points must be specific to the topic — never generic advice.",
        card_count = card_count
    );

    let user = format!(
        "Topic/task: {prompt}\nTheme name (for mood, not output): {theme_name}\n\nWrite the outline JSON now."
    );

    (
        vec![ChatMsg::system(sys), ChatMsg::user(user)],
        crate::llm::ChatOptions { temperature: 0.8, max_tokens: 2400, json_mode: true, stop: vec![] },
    )
}

/// Generate the content of a single card as markdown (streamed). Returns (messages, options).
pub fn card_content(
    kind: &str,
    tone: &str,
    doc_title: &str,
    doc_subtitle: &str,
    outline_titles: &[String],
    card_index: usize,
    card_title: &str,
    points: &[String],
    visual: &str,
    total_cards: usize,
) -> (Vec<ChatMsg>, crate::llm::ChatOptions) {
    let kind_inst = kind_instructions(kind);
    let tone_inst = tone_instructions(tone);

    let is_cover = card_index == 0;
    let is_last = card_index == total_cards.saturating_sub(1);

    let layout_hint = if is_cover {
        "This is the cover card: a strong title, a one-sentence hook paragraph, and 3 short bullets previewing what's inside."
    } else if is_last {
        "This is the closing card: a short summary paragraph plus 2-3 'next steps' bullets, or a memorable closing statement."
    } else {
        match points.len() {
            0..=1 => "One short paragraph plus one or two bullets.",
            2..=3 => "2-3 concise bullets, each one sentence. Optionally one bold key phrase.",
            _ => "3-4 concise bullets, each one sentence.",
        }
    };

    let neighbors = {
        let mut s = String::from("Outline of all cards:\n");
        for (i, t) in outline_titles.iter().enumerate() {
            s.push_str(&format!(
                "{}. {}\n",
                i + 1,
                if i == card_index { format!("{t}  <-- THIS CARD") } else { t.clone() }
            ));
        }
        s
    };

    let sys = format!(
        "{SYSTEM}\n{kind_inst}\n{tone_inst}\n\
You write the content of ONE card of a larger piece. Output ONLY markdown for this card, using this exact structure:\n\
1. FIRST line: `## {card_title}` (the card title, as a heading).\n\
2. Then the body, using this grammar:\n\
   - Paragraphs: plain text lines.\n\
   - Bullets: lines starting with \"- \".\n\
   - Numbered steps: lines like \"1. ...\".\n\
   - Bold: **text**. Inline code: `text`.\n\
   - A key metric may be a stat line: **42%** followed by what it means.\n\
3. Only if this is a quote card, start the body with \"> \" followed by the quote.\n\
Never wrap the title in quotes, \"\"\". No code fences. No explanation of what you are doing.\n\
Keep it tight: {layout_hint}\n{neighbors}"
    );

    let user = format!(
        "Document title: {doc_title}\nDocument subtitle: {doc_subtitle}\nCard {n}/{total}: \"{card_title}\"\nKey points to cover:\n{}\nVisual idea (inspiration only, do not mention it): {visual}\n\nWrite the card markdown now.",
        points.iter().map(|p| format!("- {p}")).collect::<Vec<_>>().join("\n"),
        n = card_index + 1,
        total = total_cards
    );

    (
        vec![ChatMsg::system(sys), ChatMsg::user(user)],
        crate::llm::ChatOptions { temperature: 0.75, max_tokens: 550, json_mode: false, stop: vec!["\n##".into(), "\n# ".into()] },
    )
}

/// Rewrite selected text with an action. Returns (messages, options).
pub fn rewrite(action: &str, selection: &str, context: &str) -> (Vec<ChatMsg>, crate::llm::ChatOptions) {
    let action_text: String = match action {
        "improve" => "Rewrite it to be clearer, more vivid and better written. Keep roughly the same length.".into(),
        "expand" => "Expand it with 1-2 more sentences of substance (no fluff).".into(),
        "shorten" => "Shorten it to the essential idea, at most half the length.".into(),
        "spelling" => "Fix grammar, spelling and punctuation. Keep everything else identical.".into(),
        "formal" => "Rewrite in a formal, professional register.".into(),
        "casual" => "Rewrite in a casual, friendly register.".into(),
        "bulletize" => "Convert the text into 2-4 concise bullet points (lines starting with \"- \").".into(),
        other => format!("Rewrite it with this instruction: {other}"),
    };

    let sys = format!(
        "{SYSTEM}\nYou rewrite a selected passage from a document. Output ONLY the rewritten text — no quotes around it, no explanations, no markdown code fences."
    );
    let user = format!("Context (for reference only, do not repeat it):\n{context}\n\nSelected text to rewrite:\n---\n{selection}\n---\n\nTask: {action_text}");

    (
        vec![ChatMsg::system(sys), ChatMsg::user(user)],
        crate::llm::ChatOptions { temperature: 0.6, max_tokens: 400, json_mode: false, stop: vec![] },
    )
}

/// Continue writing after the cursor (streamed continuation).
pub fn continue_writing(context: &str, kind: &str) -> (Vec<ChatMsg>, crate::llm::ChatOptions) {
    let kind_inst = kind_instructions(kind);
    let sys = format!(
        "{SYSTEM}\n{kind_inst}\nYou continue writing a document from where it stops. Output ONLY the continuation (1-3 sentences), no repetition of existing text, no headings, no explanation."
    );
    let user = format!("Document so far:\n---\n{context}\n---\n\nWrite the continuation now.");
    (
        vec![ChatMsg::system(sys), ChatMsg::user(user)],
        crate::llm::ChatOptions { temperature: 0.8, max_tokens: 220, json_mode: false, stop: vec![] },
    )
}

/// AI chat about the document (streamed).
pub fn chat_about(doc_title: &str, doc_text: &str, history: &[crate::llm::ChatMsg], question: &str) -> Vec<ChatMsg> {
    let sys = format!(
        "{SYSTEM}\nYou are a helpful assistant embedded in a document editor. The user is working on this document:\n\nTitle: {doc_title}\n\n---\n{doc_text}\n---\n\nAnswer questions about it, suggest improvements, or help brainstorm. Be concise and concrete. Use markdown lists sparingly. If asked to write content, output only the content."
    );
    let mut msgs = vec![ChatMsg::system(sys)];
    // keep last 6 turns to fit the small context comfortably
    let start = history.len().saturating_sub(6);
    msgs.extend(history[start..].iter().cloned());
    msgs.push(ChatMsg::user(question.to_string()));
    msgs
}

/// Generate a decorative SVG visual for a card (theme-aware, sanitized afterwards).
pub fn visual_svg(theme_name: &str, palette: &str, query: &str, style: &str) -> (Vec<ChatMsg>, crate::llm::ChatOptions) {
    let style_inst = match style {
        "abstract" => "Style: abstract geometric composition (circles, arcs, blobs, lines) — evocative, not literal.",
        "icons" => "Style: a small set (1-3) of simple, bold, flat icons arranged in a balanced composition.",
        "illustration" => "Style: a clean flat illustration of the concept with simple shapes.",
        _ => "Style: abstract geometric composition.",
    };

    let sys = format!(
        "{SYSTEM}\nYou generate single SVG graphics for presentation cards. {style_inst}\n\
Output ONLY raw SVG code (starting with <svg and ending with </svg>) with NO explanations, NO markdown fences, NO DOCTYPE, NO xml declaration.\n\
Hard rules:\n\
- viewBox=\"0 0 800 600\", width=\"800\" height=\"600\"\n\
- Use ONLY these theme colors: {palette} (plus white/black at low opacity for texture).\n\
- Rounded, soft shapes; use gradients via <defs><linearGradient>.\n\
- No <text> elements, no <foreignObject>, no <image>, no external references, no scripts, no event attributes.\n\
- Keep it under 60 elements.\n\
- The concept must be visually relevant to the query."
    );
    let user = format!("Theme: {theme_name}\nConcept to illustrate: {query}\n\nOutput the SVG now.");

    (
        vec![ChatMsg::system(sys), ChatMsg::user(user)],
        crate::llm::ChatOptions { temperature: 0.9, max_tokens: 1400, json_mode: false, stop: vec![] },
    )
}
