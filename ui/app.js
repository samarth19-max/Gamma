/* GammaLocal — single-file frontend.
 * All state lives in this module; DOM is built via el() helpers to keep XSS-safety.
 */
'use strict';

const App = (() => {
  // ---------- state ----------
  const state = {
    view: 'dashboard',      // dashboard | editor | present
    docs: [],
    templates: [],
    themes: [],
    doc: null,              // full doc JSON in editor
    cardEls: [],            // references to rendered card elements
    aiStatus: { ready: false, model: '' },
    selectedCard: 0,
    generating: false,
    chat: [],
    share: null,
    undoStack: [],
    redoStack: [],
    restoring: false,
    continueDraft: null, // {id, title, cardCount} when a half-baked doc is opened
  };

  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
  const esc = (s) => String(s).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));

  function el(tag, attrs = {}, ...children) {
    const n = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (k === 'class') n.className = v;
      else if (k === 'html') n.innerHTML = v;
      else if (k.startsWith('on') && typeof v === 'function') n.addEventListener(k.slice(2), v);
      else if (v !== null && v !== undefined && v !== false) n.setAttribute(k, v === true ? '' : v);
    }
    for (const c of children.flat()) {
      if (c === null || c === undefined || c === false) continue;
      n.appendChild(c instanceof Node ? c : document.createTextNode(String(c)));
    }
    return n;
  }

  // ---------- API ----------
  async function api(path, opts = {}) {
    const res = await fetch(path, {
      headers: opts.body && typeof opts.body === 'string' ? {'Content-Type':'application/json'} : undefined,
      ...opts,
    });
    if (!res.ok) {
      let msg = res.statusText;
      try { const j = await res.json(); msg = j.message || j.error || msg; } catch (_) {}
      throw new Error(msg);
    }
    const ct = res.headers.get('content-type') || '';
    if (ct.includes('application/json')) return res.json();
    if (ct.includes('application/octet-stream') || ct.includes('application/vnd.') || ct.includes('application/pdf') || ct.includes('text/markdown')) return res.blob();
    return res.text();
  }

  // SSE reader: onEvent({name, data})
  async function sse(path, body, onEvent, signal) {
    const res = await fetch(path, {
      method: 'POST',
      headers: {'Content-Type':'application/json'},
      body: JSON.stringify(body),
      signal,
    });
    if (!res.ok) {
      let msg = res.statusText;
      try { const j = await res.json(); msg = j.message || j.error || msg; } catch (_) {}
      throw new Error(msg);
    }
    const reader = res.body.getReader();
    const dec = new TextDecoder();
    let buf = '';
    for (;;) {
      const {done, value} = await reader.read();
      if (done) break;
      buf += dec.decode(value, {stream:true});
      let idx;
      while ((idx = buf.indexOf('\n\n')) >= 0) {
        const raw = buf.slice(0, idx);
        buf = buf.slice(idx + 2);
        let name = 'message', data = '';
        for (const line of raw.split('\n')) {
          if (line.startsWith('event:')) name = line.slice(6).trim();
          else if (line.startsWith('data:')) data += line.slice(5).trim();
        }
        let parsed = null;
        try { parsed = data ? JSON.parse(data) : {}; } catch (_) { parsed = {raw:data}; }
        onEvent({name, data: parsed});
      }
    }
  }

  // ---------- toast ----------
  function toast(msg, kind = '') {
    const t = el('div', {class: `toast ${kind}`}, msg);
    $('#toasts').appendChild(t);
    setTimeout(() => { t.style.opacity = '0'; t.style.transition = 'opacity .4s'; setTimeout(() => t.remove(), 400); }, 4200);
  }
  function toastErr(msg) { toast(msg, 'err'); }

  // ---------- theme helpers ----------
  function themeVars(themeId) {
    // Tolerate partial theme objects: fall back to the complete Aurora palette
    // whenever a theme entry lacks color data (e.g. status before first load).
    const fallback = {colors:{bg:'#f6f7fb',surface:'#ffffff',text:'#1a1d29',muted:'#5c6270',accent1:'#6d5ef2',accent2:'#22b8cf',accent3:'#f7b731'}, fonts:{display:"'Sora', 'Inter', sans-serif", body:"'Inter', sans-serif"}};
    const found = state.themes.find(x => x.id === themeId);
    const t = (found && found.colors) ? found : fallback;
    const c = t.colors;
    return {
      '--t-surface': c.surface, '--t-text': c.text, '--t-muted': c.muted,
      '--t-a1': c.accent1, '--t-a2': c.accent2, '--t-a3': c.accent3,
      '--t-display': (t.fonts && t.fonts.display) || 'inherit',
    };
  }
  function applyVars(node, vars) {
    for (const [k,v] of Object.entries(vars)) node.style.setProperty(k, v);
    return node;
  }

  // ---------- boot ----------
  async function boot() {
    applyRoute();
    await Promise.allSettled([
      api('/api/ai/status').then(s => {
        state.aiStatus = {ready: s.llm_ready, model: s.model, ctx: s.ctx};
        if (!s.themes || !s.themes.length) {
          // status only includes partial theme info; fetch full themes below
        }
      }),
      api('/api/docs').then(r => state.docs = r.docs),
      api('/api/templates').then(r => state.templates = r.templates),
      api('/api/docs').catch(() => {}),
    ]);
    // Full themes: derive from a static registry mirrored from the server. The
    // server includes them on /api/ai/status; fill from CSS vars if minimal.
    try {
      const st = await api('/api/ai/status');
      state.themes = st.themes || [];
    } catch (_) {}
    renderTopNav();
    if (state.view === 'dashboard') renderDashboard();
    else if (state.view === 'editor') await openEditor(state.docId, {fromBoot:true});
  }

  // ---------- router ----------
  function applyRoute() {
    const path = location.pathname;
    const hash = location.hash;
    if (hash.startsWith('#/edit/')) {
      state.view = 'editor';
      state.docId = hash.slice(7);
    } else if (hash.startsWith('#/present/')) {
      state.view = 'present';
      state.docId = hash.slice(10);
    } else {
      state.view = 'dashboard';
    }
  }
  function go(path) {
    location.hash = path;
  }
  window.addEventListener('hashchange', () => { applyRoute(); boot(); });

  function renderTopNav() {
    const dot = state.aiStatus.ready ? 'on' : (state.aiStatus.model ? 'warm' : '');
    const nav = el('div', {class:'topnav'},
      el('div', {class:'logo', onclick: () => go('/')},
        el('span', {html: LOGO_SVG}),
        el('span', {}, 'GammaLocal'),
        el('span', {class:'local'}, 'local'),
      ),
      el('div', {class:'searchbox'},
        el('span', {}, '⌕'),
        el('input', {type:'text', placeholder:'Search your documents…', value: state.search || '',
          oninput: (e) => { state.search = e.target.value; debounceSearch(); }}),
      ),
      el('div', {class:'nav-right'},
        el('div', {class:'ai-status'},
          el('span', {class:`dot ${dot}`}),
          el('span', {}, state.aiStatus.ready ? `AI ready (${esc(state.aiStatus.model)})` : 'AI warming…'),
        ),
        el('button', {class:'btn primary small', onclick: () => openCreateModal()}, '+ Create'),
      ),
    );
    const app = $('#app');
    app.innerHTML = '';
    app.appendChild(nav);
    app.appendChild(el('div', {id:'view', style:'flex:1; display:flex; flex-direction:column; min-height:0;'}));
  }

  const LOGO_SVG = `<svg viewBox="0 0 100 100"><defs><linearGradient id="lg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#6d5ef2"/><stop offset="1" stop-color="#22b8cf"/></linearGradient></defs><rect width="100" height="100" rx="24" fill="url(#lg)"/><path d="M28 68 L50 28 L72 68" stroke="white" stroke-width="9" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>`;

  let searchTimer;
  function debounceSearch() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(async () => {
      try {
        const r = await api(`/api/docs/search?q=${encodeURIComponent(state.search || '')}`);
        state.docs = r.docs;
        renderDocGrid();
      } catch (e) { toastErr(e.message); }
    }, 250);
  }

  // ---------- dashboard ----------
  function renderDashboard() {
    const view = $('#view');
    const wrap = el('div', {class:'dash'});
    view.innerHTML = '';
    view.appendChild(wrap);

    wrap.appendChild(el('div', {class:'hero'},
      el('h1', {}, 'Make something people want to read.'),
      el('p', {}, 'AI presentations, documents & webpages — generated and edited 100% on this machine. Nothing leaves your computer.'),
    ));

    const cta = el('div', {class:'create-cta'},
      ctaCard('✨', 'Create with AI', 'Paste notes, give a prompt — get a polished draft.', () => openCreateModal(), true),
      ctaCard('📊', 'New presentation', 'Start from a blank 16:9 deck.', () => createBlank('presentation')),
      ctaCard('📄', 'New document', 'Write a report, guide or notes.', () => createBlank('document')),
      ctaCard('🌐', 'New webpage', 'A shareable single-page site.', () => createBlank('webpage')),
      ctaCard('📥', 'Import file', 'Markdown, Word, PowerPoint, PDF, text, HTML.', () => importDialog()),
      ctaCard('🔗', 'Import from URL', 'Turn a public web page into cards.', () => importUrlDialog()),
    );
    wrap.appendChild(cta);

    const sec = el('div', {class:'section-h'},
      el('h2', {}, 'Your documents'),
      el('span', {class:'muted-link', style:'cursor:pointer', onclick: async () => { state.docs = (await api('/api/docs?trash=true')).docs; renderDocGrid(); }}, 'Trash'),
    );
    wrap.appendChild(sec);
    wrap.appendChild(el('div', {id:'doc-grid'}));

    wrap.appendChild(el('div', {class:'section-h'}, el('h2', {}, 'Templates')));
    const tg = el('div', {class:'tpl-grid'});
    for (const t of state.templates) {
      tg.appendChild(el('div', {class:'tpl-card', onclick: () => useTemplate(t)},
        el('h4', {}, t.title),
        el('p', {}, t.description),
        el('div', {style:'margin-top:8px; font-size:.7rem; color:var(--muted); text-transform:uppercase; letter-spacing:.08em;'}, `${t.kind} · ${t.theme}`),
      ));
    }
    wrap.appendChild(tg);
    renderDocGrid();
  }

  function ctaCard(icon, title, desc, onclick, primary=false) {
    return el('div', {class:`cta-card ${primary ? 'gen' : ''}`, onclick},
      el('span', {class:'ic'}, icon),
      el('h3', {}, title),
      el('p', {}, desc),
    );
  }

  function renderDocGrid() {
    const grid = $('#doc-grid');
    if (!grid) return;
    grid.innerHTML = '';
    if (!state.docs.length) {
      grid.appendChild(el('div', {class:'empty-state'}, 'No documents here yet. Create one with AI, pick a template, or import a file.'));
      return;
    }
    const wrap = el('div', {class:'doc-grid'});
    for (const d of state.docs) {
      const tile = el('div', {class:`doc-tile ${d.kind}`,
        onclick: (e) => { if (e.target.closest('.actions')) return; go(`/edit/${d.id}`); }},
        el('div', {class:'actions'},
          el('button', {class:'btn icon small', title:'Duplicate', onclick: async (e) => { e.stopPropagation(); await duplicateDoc(d.id); }}, '⧉'),
          el('button', {class:'btn icon small', title:'Delete', onclick: async (e) => { e.stopPropagation(); await deleteDoc(d.id); }}, '🗑'),
        ),
        el('span', {class:'kind-badge'}, d.kind),
        el('h3', {}, d.title),
        el('div', {class:'meta'},
          el('span', {}, `${d.card_count || 0} cards · ${new Date(d.updated_at).toLocaleDateString()}`),
          el('span', {class:'shared-mark'}, d.share_enabled ? '● public' : ''),
        ),
      );
      wrap.appendChild(tile);
    }
    grid.appendChild(wrap);
  }

  async function createBlank(kind) {
    try {
      const r = await api('/api/docs', {method:'POST', body: JSON.stringify({kind, title:'Untitled'})});
      go(`/edit/${r.id}`);
      setTimeout(() => openEditor(r.id), 10);
    } catch (e) { toastErr(e.message); }
  }

  async function duplicateDoc(id) {
    try {
      const d = await api(`/api/docs/${id}`);
      const r = await api('/api/docs', {method:'POST', body: JSON.stringify({kind:d.kind, title: d.title + ' (copy)', theme:d.theme})});
      await api(`/api/docs/${r.id}`, {method:'PATCH', body: JSON.stringify({data: d.document, subtitle: d.document.subtitle})});
      toast('Duplicated');
      state.docs = (await api('/api/docs')).docs;
      renderDocGrid();
    } catch (e) { toastErr(e.message); }
  }

  async function deleteDoc(id) {
    try {
      await api(`/api/docs/${id}`, {method:'DELETE'});
      toast('Moved to trash');
      state.docs = (await api('/api/docs')).docs;
      renderDocGrid();
    } catch (e) { toastErr(e.message); }
  }

  async function useTemplate(t) {
    try {
      const r = await api('/api/docs', {method:'POST', body: JSON.stringify({kind:t.kind, title:t.title, theme:t.theme})});
      const cards = (t.cards || []).map(c => ({id: crypto.randomUUID(), layout:c.layout || 'title-body', blocks:c.blocks || [], notes:''}));
      await api(`/api/docs/${r.id}`, {method:'PATCH', body: JSON.stringify({data:{subtitle:'', cards, visual_style:'illustration'}})});
      go(`/edit/${r.id}`);
      setTimeout(() => openEditor(r.id), 10);
    } catch (e) { toastErr(e.message); }
  }

  // ---------- modals ----------
  function modal(content, maxWidth=680) {
    const root = $('#modal-root');
    const backdrop = el('div', {class:'modal-backdrop', onclick: (e) => { if (e.target === backdrop) closeModal(); }});
    const m = el('div', {class:'modal', style:`max-width:${maxWidth}px;`});
    m.appendChild(content);
    backdrop.appendChild(m);
    root.innerHTML = '';
    root.appendChild(backdrop);
    return backdrop;
  }
  function closeModal() { $('#modal-root').innerHTML = ''; }

  let wiz = {prompt:'', kind:'presentation', count:8, tone:'professional', audience:'', theme:'aurora', visuals:true};

  function openCreateModal(tab='ai') {
    const content = el('div');
    content.appendChild(el('h2', {}, 'Create something new'));
    content.appendChild(el('p', {class:'sub'}, 'The AI runs on this machine — your ideas stay yours.'));

    const tabs = el('div', {class:'tabs'},
      tabBtn('AI generate', 'ai', tab), tabBtn('Blank', 'blank', tab), tabBtn('Import', 'import', tab),
    );
    content.appendChild(tabs);

    const body = el('div', {id:'modal-tab-body'});
    content.appendChild(body);

    function renderTab(which) {
      body.innerHTML = '';
      if (which === 'ai') body.appendChild(renderAiForm());
      else if (which === 'blank') body.appendChild(renderBlankForm());
      else body.appendChild(renderImportForm());
    }
    renderTab(tab);
    modal(content);
  }
  function tabBtn(label, id, active) {
    return el('button', {class:`tab ${id===active ? 'active' : ''}`, onclick: (e) => {
      e.target.parentElement.querySelectorAll('.tab').forEach(t => t.classList.remove('active'));
      e.target.classList.add('active');
      const body = $('#modal-tab-body');
      body.innerHTML = '';
      if (id === 'ai') body.appendChild(renderAiForm());
      else if (id === 'blank') body.appendChild(renderBlankForm());
      else body.appendChild(renderImportForm());
    }}, label);
  }

  function renderAiForm() {
    const wrap = el('div');
    const prompt = el('textarea', {rows:4, placeholder:'e.g. A pitch deck for a meal-planning app for busy parents, with market size and a 12-month roadmap', value: wiz.prompt,
      oninput: (e) => wiz.prompt = e.target.value});
    wrap.appendChild(el('div', {class:'field'}, el('label', {}, 'What do you want to make?'), prompt));

    const kinds = el('div', {class:'seg'},
      ...[['presentation','📊 Presentation'],['document','📄 Document'],['webpage','🌐 Webpage']].map(([k,l]) =>
        el('button', {class: wiz.kind===k ? 'active' : '', onclick: (e) => { wiz.kind=k; e.target.parentElement.querySelectorAll('button').forEach(b=>b.classList.remove('active')); e.target.classList.add('active'); }}, l)),
    );
    wrap.appendChild(el('div', {class:'field'}, el('label', {}, 'Format'), kinds));

    const countVal = el('span', {class:'slider-val'}, String(wiz.count));
    const count = el('input', {type:'range', min:2, max:20, value:wiz.count,
      oninput: (e) => { wiz.count = +e.target.value; countVal.textContent = e.target.value; }});
    wrap.appendChild(el('div', {class:'field'}, el('label', {}, 'Number of cards'), el('div', {class:'slider-row'}, count, countVal)));

    const toneSel = el('select', {onchange: e => wiz.tone = e.target.value},
      ...['professional','casual','persuasive','academic','fun'].map(t => el('option', {value:t, selected: wiz.tone===t ? 'selected': null}, t)));
    wrap.appendChild(el('div', {class:'field'}, el('label', {}, 'Tone'), toneSel));

    const aud = el('input', {type:'text', placeholder:'e.g. seed-stage investors, new hires, clients…', value: wiz.audience,
      oninput: e => wiz.audience = e.target.value});
    wrap.appendChild(el('div', {class:'field'}, el('label', {}, 'Audience (optional)'), aud));

    wrap.appendChild(el('div', {class:'field'}, el('label', {}, 'Theme'),
      el('div', {class:'theme-swatches'}, ...state.themes.map(t =>
        el('div', {class:`swatch ${wiz.theme===t.id ? 'active' : ''}`, title:t.name,
          style: `background: linear-gradient(135deg, ${t.colors ? t.colors.accent1 : '#6d5ef2'}, ${t.colors ? t.colors.accent2 : '#22b8cf'});`,
          onclick: (e) => { wiz.theme = t.id; e.target.parentElement.querySelectorAll('.swatch').forEach(s=>s.classList.remove('active')); e.target.classList.add('active'); }},
          el('span', {class:'nm'}, t.name))))));

    const vis = el('input', {type:'checkbox', checked: wiz.visuals ? 'checked': null, onchange: e => wiz.visuals = e.target.checked});
    wrap.appendChild(el('div', {class:'field', style:'display:flex; gap:10px; align-items:center;'}, vis, el('label', {style:'margin:0; font-weight:500; color:var(--text);'}, 'Generate AI illustrations for each card')));

    const genBtn = el('button', {class:'btn primary', onclick: () => startGeneration(genBtn)}, '✨ Generate');
    const cancelBtn = el('button', {class:'btn ghost', onclick: closeModal}, 'Cancel');
    wrap.appendChild(el('div', {class:'modal-actions'}, cancelBtn, genBtn));
    return wrap;
  }

  function renderBlankForm() {
    const wrap = el('div');
    wrap.appendChild(el('div', {class:'create-cta'},
      ctaCard('📊', 'Blank presentation', '16:9 slide deck you build card by card.', () => { closeModal(); createBlank('presentation'); }),
      ctaCard('📄', 'Blank document', 'Continuous-flow document.', () => { closeModal(); createBlank('document'); }),
      ctaCard('🌐', 'Blank webpage', 'Single-page website you can publish.', () => { closeModal(); createBlank('webpage'); }),
    ));
    return wrap;
  }

  function renderImportForm() {
    const wrap = el('div');
    const file = el('input', {type:'file', accept:'.md,.markdown,.txt,.html,.htm,.docx,.pptx,.pdf', style:'width:100%; color:var(--muted);'});
    wrap.appendChild(el('div', {class:'field'}, el('label', {}, 'Choose a file (md, txt, html, docx, pptx, pdf)'), file));
    const btn = el('button', {class:'btn primary', onclick: async () => {
      const f = file.files[0];
      if (!f) return toastErr('Choose a file first');
      btn.disabled = true; btn.textContent = 'Importing…';
      try {
        const fd = new FormData(); fd.append('file', f);
        const res = await fetch('/api/import', {method:'POST', body: fd});
        if (!res.ok) throw new Error((await res.json()).message || res.statusText);
        const r = await res.json();
        closeModal();
        state.docs = (await api('/api/docs')).docs;
        go(`/edit/${r.id}`);
        setTimeout(() => openEditor(r.id), 10);
      } catch (e) { toastErr(e.message); btn.disabled=false; btn.textContent='Import'; }
    }}, 'Import file');
    wrap.appendChild(el('div', {class:'modal-actions'}, btn));
    return wrap;
  }

  function importDialog() { openCreateModal('import'); }

  function importUrlDialog() {
    const content = el('div');
    content.appendChild(el('h2', {}, 'Import a web page'));
    content.appendChild(el('p', {class:'sub'}, 'We fetch the page on this machine (private addresses are blocked) and split it into cards.'));
    const input = el('input', {type:'text', placeholder:'https://example.com/article', style:'width:100%;'});
    content.appendChild(el('div', {class:'field'}, el('label', {}, 'Public URL'), input));
    const btn = el('button', {class:'btn primary', onclick: async () => {
      if (!/^https?:\/\//.test(input.value)) return toastErr('Enter a full http(s) URL');
      btn.disabled = true; btn.textContent = 'Fetching…';
      try {
        const r = await api('/api/import/url', {method:'POST', body: JSON.stringify({url: input.value})});
        closeModal();
        state.docs = (await api('/api/docs')).docs;
        go(`/edit/${r.id}`);
        setTimeout(() => openEditor(r.id), 10);
      } catch (e) { toastErr(e.message); btn.disabled=false; btn.textContent='Import'; }
    }}, 'Import page');
    content.appendChild(el('div', {class:'modal-actions'}, btn));
    modal(content, 560);
  }

  // ---------- generation pipeline ----------
  async function startGeneration(btn) {
    if (!wiz.prompt.trim()) return toastErr('Tell me what to make first.');
    btn.disabled = true; btn.textContent = 'Thinking up an outline…';

    let outline;
    try {
      outline = await api('/api/ai/outline', {method:'POST', body: JSON.stringify({
        prompt: wiz.prompt, kind: wiz.kind, card_count: wiz.count,
        tone: wiz.tone, audience: wiz.audience, theme: wiz.theme,
      })});
    } catch (e) {
      toastErr(e.message); btn.disabled=false; btn.textContent='✨ Generate'; return;
    }

    // Outline review step
    renderOutlineReview(outline, btn);
  }

  function renderOutlineReview(outline, btn) {
    const content = el('div');
    content.appendChild(el('h2', {}, 'Review the outline'));
    content.appendChild(el('p', {class:'sub'}, `${outline.cards.length} cards for “${outline.title}”. Edit titles, reorder, remove — then generate the content.`));

    const list = el('div');
    const cards = outline.cards.map(c => ({...c}));

    function redraw() {
      list.innerHTML = '';
      cards.forEach((c, i) => {
        const input = el('input', {value:c.title, oninput: e => c.title = e.target.value});
        list.appendChild(el('div', {class:'outline-card'},
          el('span', {class:'idx'}, String(i+1)),
          el('div', {style:'flex:1'},
            input,
            el('div', {class:'pts'}, (c.points || []).slice(0,3).join(' · ')),
          ),
          el('button', {class:'btn icon small', title:'Up', onclick: () => { if (i>0) { [cards[i-1],cards[i]] = [cards[i],cards[i-1]]; redraw(); } }}, '↑'),
          el('button', {class:'btn icon small', title:'Down', onclick: () => { if (i<cards.length-1) { [cards[i+1],cards[i]] = [cards[i],cards[i+1]]; redraw(); } }}, '↓'),
          el('button', {class:'btn icon small', title:'Remove', onclick: () => { cards.splice(i,1); redraw(); }}, '✕'),
        ));
      });
    }
    redraw();
    content.appendChild(list);

    const back = el('button', {class:'btn ghost', onclick: () => { closeModal(); openCreateModal(); }}, '← Back');
    const goBtn = el('button', {class:'btn primary', onclick: () => {
      closeModal();
      state.doc = {id: outline.doc_id, title: outline.title, subtitle: outline.subtitle,
        kind: wiz.kind, theme: wiz.theme, document:{subtitle: outline.subtitle, cards:[], visual_style:'illustration'}};
      go(`/edit/${outline.doc_id}`);
      setTimeout(() => {
        openEditor(outline.doc_id, {generate: cards, tone: wiz.tone, visuals: wiz.visuals});
      }, 10);
    }}, 'Generate content →');
    content.appendChild(el('div', {class:'modal-actions'}, back, goBtn));
    modal(content, 720);
  }

  // ---------- editor ----------
  async function openEditor(id, opts = {}) {
    state.view = 'editor';
    state.docId = id;
    state.chat = [];
    const app = $('#app');

    let data;
    if (!opts.generate && (!state.doc || state.doc.id !== id)) {
      try {
        data = await api(`/api/docs/${id}`);
      } catch (e) {
        toastErr('Could not open document: ' + e.message);
        go('/');
        return;
      }
      state.doc = {
        id: data.id, title: data.title, kind: data.kind, theme: data.theme,
        document: data.document,
        meta: data.meta,
        share: {enabled: data.share_enabled, slug: data.share_slug},
      };
      const cards = state.doc.document.cards || [];
      const hasEmpty = cards.some(c => !c.blocks || c.blocks.length === 0);
      state.continueDraft = (cards.length === 0 || hasEmpty || cards.length < 3)
        ? { id: data.id, title: data.title, cardCount: cards.length }
        : null;
    } else {
      data = {id, title: state.doc.title, kind: state.doc.kind, theme: state.doc.theme, document: state.doc.document};
      if (!data.kind) data.kind = 'presentation';
    }
    state.themes = Array.isArray(state.themes) ? state.themes : [];
    renderEditorShell();
    renderAllCards();

    if (opts.generate) {
      runCardGeneration(opts.generate, opts.tone, opts.visuals);
    }
  }

  function renderEditorShell() {
    const d = state.doc;
    const app = $('#app');
    app.innerHTML = '';
    const kindIcons = {presentation:'📊', document:'📄', webpage:'🌐'};

    const top = el('div', {class:'ed-topbar'},
      el('button', {class:'btn ghost small', onclick: async () => { await saveNow(); go('/'); }}, '← Dashboard'),
      el('span', {style:'color:var(--muted);'}, kindIcons[d.kind] || ''),
      el('input', {class:'ed-title-input', value:d.title, id:'doc-title',
        onfocus: () => snapshot(),
        oninput: e => { state.doc.title = e.target.value; queueSave(); }}),
      el('span', {class:'save-state', id:'save-state'}, 'Saved'),
      el('div', {class:'ed-actions'},
        el('button', {class:'btn small', onclick: () => presentMode()}, '▶ Present'),
        el('button', {class:'btn small', onclick: () => togglePanel('ai')}, '✨ AI'),
        el('button', {class:'btn small', onclick: () => togglePanel('theme')}, '🎨 Theme'),
        el('button', {class:'btn small', onclick: () => togglePanel('export')}, '⬇ Export'),
        el('button', {class:'btn small', onclick: () => togglePanel('share')}, '🔗 Share'),
        el('button', {class:'btn primary small', onclick: () => { snapshot(); state.doc.document.cards.push(newCard('title-body')); renderAllCards(); queueSave(); }}, '+ Card'),
        el('button', {class:'btn small', title:'Undo (Ctrl/Cmd+Z)', onclick: () => undo()}, '↶'),
        el('button', {class:'btn small', title:'Redo (Ctrl/Cmd+Shift+Z)', onclick: () => redo()}, '↷'),
      ),
    );
    app.appendChild(top);

    const banner = el('div', {class:'continue-banner', id:'continue-banner'},
      el('div', {class:'continue-inner'},
        el('div', {class:'continue-text'},
          el('b', {}, '✨ This draft is ready to grow'),
          el('span', {}, 'Let AI add new cards that build on what\'s already here.'),
        ),
        el('button', {class:'btn primary small', onclick: () => openContinueModal()}, 'Continue this draft'),
      ),
    );
    const body = el('div', {class:'ed-body'},
      el('div', {class:'canvas-wrap', id:'canvas-wrap', onscroll: onCanvasScroll},
        banner,
        el('div', {class:`canvas ${d.kind === 'document' ? 'docmode' : d.kind === 'webpage' ? 'webmode' : ''}`, id:'canvas'})),
      el('div', {class:'right-panel', id:'right-panel', style:'display:none;'})
    );
    banner.style.display = state.continueDraft ? 'block' : 'none';
    app.appendChild(body);
    renderPanel(state.panel || null);
  }

  function openContinueModal() {
    const cards = state.doc.document.cards || [];
    const existing = cards.map(c => {
      const t = (c.blocks.find(b => b.type === 'heading') || {}).text || 'Untitled';
      return `## ${t}`;
    }).join('\n');

    const content = el('div');
    content.appendChild(el('h2', {}, 'Continue this draft'));
    content.appendChild(el('p', {class:'sub'}, 'AI will add new cards that build on what\'s already here — without repeating it.'));

    const prompt = el('textarea', {rows:3, placeholder:'What should the next part cover?', value: state.continueDraft?.prompt || ''});
    content.appendChild(el('div', {class:'field'}, el('label', {}, 'What should the next part cover?'), prompt));

    const count = el('input', {type:'number', min:2, max:10, value:6, style:'width:100%;'});
    content.appendChild(el('div', {class:'field'}, el('label', {}, 'Cards to add'), count));

    const btn = el('button', {class:'btn primary', onclick: async () => {
      if (!prompt.value.trim()) return toastErr('Tell me what to add first.');
      const n = Math.max(2, Math.min(10, parseInt(count.value, 10) || 6));
      const existingTitles = cards.map(c => (c.blocks.find(b => b.type === 'heading') || {}).text || 'Untitled');
      const existingSummary = cards.map(c => {
        const t = (c.blocks.find(b => b.type === 'heading') || {}).text || 'Untitled';
        const rest = c.blocks.filter(b => b.type !== 'heading').map(b => b.md || b.text || (b.items||[]).join(', ')).join(' ');
        return `- ${t}: ${rest.slice(0, 180)}`;
      }).join('\n');
      const composedPrompt = `${prompt.value}\n\nExisting cards already in the document (do not repeat them):\n${existingSummary}\n\nContinue the document with new cards that build on what exists.`;
      btn.disabled = true; btn.textContent = 'Designing continuation…';
      try {
        const outline = await api('/api/ai/outline', {method:'POST', body: JSON.stringify({
          prompt: composedPrompt,
          kind: state.doc.kind,
          card_count: n,
          tone: 'professional',
          audience: '',
          theme: state.doc.theme,
        })});
        closeModal();
        const newCards = outline.cards.map(c => ({ title: c.title, points: c.points, layout: c.layout, visual: c.visual }));
        state.continueDraft = null;
        await runContinuation(newCards);
      } catch (e) {
        toastErr(e.message);
        btn.disabled = false; btn.textContent = '✨ Continue draft';
      }
    }}, '✨ Continue draft');
    content.appendChild(el('div', {class:'modal-actions'}, btn));
    modal(content, 600);
    // keep the existing outline text in the prompt if we have it
    prompt.value = state.continueDraft?.prompt || '';
  }

  async function runContinuation(newCards) {
    const banner = $('#continue-banner');
    if (banner) banner.style.display = 'none';
    state.generating = true;
    const startCount = state.doc.document.cards.length;
    const placeholders = newCards.map(c => ({id: crypto.randomUUID(), layout: c.layout || 'title-body', blocks: [], notes: ''}));
    state.doc.document.cards.push(...placeholders);
    renderAllCards();
    let currentTexts = {};
    try {
      await sse('/api/ai/cards', {
        doc_id: state.doc.id,
        theme: state.doc.theme,
        generate_visuals: true,
        cards: newCards,
        tone: 'professional',
        kind_override: state.doc.kind,
        title: state.doc.title,
        subtitle: state.doc.document.subtitle,
        append: true,
      }, ({name, data}) => {
        if (name === 'delta') {
          const idx = startCount + data.index;
          currentTexts[data.index] = (currentTexts[data.index] || '') + data.text;
          const elx = state.cardEls[idx];
          if (elx) {
            const ph = elx.querySelector('.placeholder-gen');
            if (ph) {
              ph.innerHTML = '';
              ph.appendChild(el('div', {class:'caret-blink', style:'white-space:pre-wrap; font-size:.95rem; line-height:1.6;'}, currentTexts[data.index]));
            }
          }
        }
        if (name === 'card_done') {
          const idx = startCount + data.index;
          const text = (currentTexts[data.index] || '').trim();
          const card = state.doc.document.cards[idx];
          if (card) {
            card.blocks = parseMdToBlocks(text);
            card.layout = data.layout || card.layout;
          }
          const elx = state.cardEls[idx];
          if (elx && card) elx.replaceWith(renderCard(card, idx));
        }
        if (name === 'card_error') toastErr(data.message || 'Card generation failed');
        if (name === 'done') {
          toast('Draft continued', 'ok');
        }
      });
    } catch (e) {
      toastErr('Continuation stopped: ' + e.message);
    } finally {
      state.generating = false;
      try {
        const fresh = await api(`/api/docs/${state.doc.id}`);
        state.doc.document = fresh.document;
        renderAllCards();
        await saveNow();
      } catch (_) {}
    }
  }

  function newCard(layout='title-body') {
    return {id: crypto.randomUUID(), layout, blocks: [], notes: ''};
  }

  // Keyboard shortcuts (editor only):
  //   Ctrl/Cmd+Z undo · Ctrl/Cmd+Shift+Z or Ctrl+Y redo · Ctrl/Cmd+S save
  //   Ctrl/Cmd+Enter add card · Esc close panel/present
  document.addEventListener('keydown', (e) => {
    const mod = e.ctrlKey || e.metaKey;
    if (!mod) return;
    if (state.view !== 'editor' || !state.doc) {
      if (mod && e.key.toLowerCase() === 's') {
        e.preventDefault();
        saveNow();
      }
      return;
    }
    const k = e.key.toLowerCase();
    if (k === 'z' && !e.shiftKey) {
      e.preventDefault();
      undo();
    } else if ((k === 'z' && e.shiftKey) || k === 'y') {
      e.preventDefault();
      redo();
    } else if (k === 's') {
      e.preventDefault();
      saveNow();
    } else if (k === 'enter') {
      e.preventDefault();
      snapshot();
      state.doc.document.cards.push(newCard('title-body'));
      renderAllCards();
      queueSave();
    }
  });
  // Save when the tab is hidden or closed.
  window.addEventListener('beforeunload', () => { if (state.doc) saveNow(); });
  document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'hidden' && state.doc) saveNow(); });

  // ---- card rendering ----
  function renderAllCards() {
    const canvas = $('#canvas');
    canvas.innerHTML = '';
    state.cardEls = [];
    state.doc.document.cards.forEach((card, idx) => {
      canvas.appendChild(insertRow(idx));
      const cardEl = renderCard(card, idx);
      state.cardEls.push(cardEl);
      canvas.appendChild(cardEl);
    });
    canvas.appendChild(insertRow(state.doc.document.cards.length));
  }

  function insertRow(idx) {
    return el('div', {class:'insert-row'},
      el('button', {title:'Add card here', onclick: () => {
        snapshot();
        state.doc.document.cards.splice(idx, 0, newCard('title-body'));
        renderAllCards(); queueSave();
      }}, '+'));
  }

  function renderCard(card, idx) {
    const tvars = themeVars(state.doc.theme);
    const isCover = idx === 0 && card.layout === 'cover';
    const wrap = el('section', {class:`card-el ${isCover ? 'cover-card' : ''}`, 'data-idx': idx});
    applyVars(wrap, tvars);

    const toolbar = el('div', {class:'card-toolbar'},
      el('button', {title:'Move up', onclick: (e) => { e.stopPropagation(); snapshot(); moveCard(idx,-1); }}, '↑'),
      el('button', {title:'Move down', onclick: (e) => { e.stopPropagation(); snapshot(); moveCard(idx,1); }}, '↓'),
      el('select', {style:'background:rgba(15,17,23,.85); color:#9aa3bd; border:1px solid rgba(255,255,255,.1); border-radius:7px; font-size:.75rem; padding:4px;',
        onchange: (e) => { snapshot(); card.layout = e.target.value; queueSave(); }},
        ...['cover','title-body','bullets','two-col','image-left','image-right','quote','stats','statement','blank'].map(l =>
          el('option', {value:l, selected: card.layout===l ? 'selected':null}, l)),
      ),
      el('button', {title:'Duplicate', onclick: (e) => { e.stopPropagation();
        snapshot();
        const copy = JSON.parse(JSON.stringify(card)); copy.id = crypto.randomUUID();
        state.doc.document.cards.splice(idx+1, 0, copy); renderAllCards(); queueSave(); }}, '⧉'),
      el('button', {title:'Delete card', onclick: (e) => { e.stopPropagation();
        snapshot();
        state.doc.document.cards.splice(idx, 1); renderAllCards(); queueSave(); }}, '✕'),
    );
    wrap.appendChild(toolbar);

    const inner = el('div', {class:'card-inner'});
    wrap.appendChild(inner);

    // Cover: always show title/subtitle editors even if no blocks
    if (isCover) {
      const title = card.blocks.find(b => b.type === 'heading');
      const sub = card.blocks.find(b => b.type === 'paragraph');
      inner.appendChild(el('div', {class:'blk'},
        el('div', {class:'blk heading1', contenteditable:'true', 'data-role':'title',
          onblur: (e) => { if (title) title.text = e.target.textContent; queueSave(); },
          oninput: (e) => { if (title) title.text = e.target.innerText; }},
          title ? title.text : state.doc.title)));
      const subText = sub ? sub.md : (state.doc.document.subtitle || '');
      const subNode = el('p', {class:'blk para', contenteditable:'true', style:'color:var(--t-muted);',
        onblur: (e) => { if (sub) sub.md = e.target.innerText; state.doc.document.subtitle = e.target.innerText; queueSave(); },
        oninput: (e) => { if (sub) sub.md = e.target.innerText; state.doc.document.subtitle = e.target.innerText; }});
      subNode.innerHTML = inline(subText);
      inner.appendChild(subNode);
      for (const b of card.blocks) {
        if (b === title || b === sub) continue;
        inner.appendChild(renderBlock(b, card));
      }
      // no-visual fallback for cover
      if (card.visual) {
        inner.appendChild(el('div', {class:'visual', html: card.visual}));
      }
      return wrap;
    }

    // Normal card body
    const bodyWrap = el('div', {class:'body-wrap'});
    const hasVisual = !!card.visual;
    const twoCol = hasVisual && ['image-left','image-right','two-col'].includes(card.layout);
    const col = el('div', {class: twoCol ? 'split' : ''});
    const contentCol = el('div');
    for (const b of card.blocks) contentCol.appendChild(renderBlock(b, card));
    if (!card.blocks.length) {
      contentCol.appendChild(el('div', {class:'placeholder-gen', onclick: () => generateSingleCard(idx)},
        el('span', {class:'spinner'}), el('span', {}, 'Generating content… (or click to write manually)')));
    }
    if (twoCol && hasVisual) {
      const visual = el('div', {class:'visual', html: card.visual});
      if (card.layout === 'image-left') { col.appendChild(visual); col.appendChild(contentCol); }
      else { col.appendChild(contentCol); col.appendChild(visual); }
    } else {
      col.appendChild(contentCol);
      if (hasVisual) col.appendChild(el('div', {class:'visual', html: card.visual}));
    }
    bodyWrap.appendChild(col);
    inner.appendChild(bodyWrap);
    return wrap;
  }

  function renderBlock(b, card) {
    const wrap = el('div', {class:'blk-wrap'});
    const menu = el('div', {class:'blk-menu'},
      el('button', {onclick: () => blockCmd('ai-rewrite', b, card)}, '✨ Rewrite'),
      el('button', {onclick: () => blockCmd('ai-expand', b, card)}, '↗ Expand'),
      el('button', {onclick: () => blockCmd('ai-shorten', b, card)}, '↙ Shorten'),
      el('button', {onclick: () => blockCmd('up', b, card)}, '↑'),
      el('button', {onclick: () => blockCmd('down', b, card)}, '↓'),
      el('button', {onclick: () => blockCmd('delete', b, card)}, '✕'),
    );
    wrap.appendChild(menu);

    const onEdited = (fn) => (e) => { fn(e); queueSave(); };
    let node;
    switch (b.type) {
      case 'heading': {
        const h = b.level === 1 ? 'h1' : b.level === 3 ? 'h3' : 'h2';
        node = el('div', {class:`blk heading${b.level || 2}`, contenteditable:'true',
          oninput: (e) => b.text = e.target.innerText});
        node.innerHTML = `<${h}>${inline(b.text)}</${h}>`;
        break;
      }
      case 'paragraph': {
        node = el('p', {class:'blk para', contenteditable:'true', oninput: (e) => b.md = e.target.innerText});
        node.innerHTML = inline(b.md);
        break;
      }
      case 'bullets':
      case 'numbered': {
        const listEl = el(b.type === 'numbered' ? 'ol' : 'ul');
        (b.items || []).forEach((it, i) => {
          const li = el('li', {contenteditable:'true', oninput: (e) => b.items[i] = e.target.innerText});
          li.innerHTML = inline(it);
          listEl.appendChild(li);
        });
        listEl.appendChild(el('li', {class:'muted', style:'list-style:none; color:var(--t-muted); font-size:.82rem; cursor:pointer;',
          onclick: () => { b.items.push('New point'); renderAllCards(); queueSave(); }}, '+ add item'));
        node = el('div', {class:'blk'}, listEl);
        break;
      }
      case 'quote': {
        node = el('blockquote', {class:'blk'},
          el('div', {contenteditable:'true', oninput:(e)=>b.text=e.target.innerText}, b.text),
          el('span', {class:'attr', contenteditable:'true', oninput:(e)=>b.attribution=e.target.innerText}, b.attribution || 'Attribution'));
        break;
      }
      case 'code': {
        node = el('pre', {class:'blk', contenteditable:'true', oninput:(e)=>b.code=e.target.innerText}, b.code);
        break;
      }
      case 'callout': {
        node = el('div', {class:`blk callout ${b.variant === 'warn' ? 'warn' : ''}`, contenteditable:'true', oninput:(e)=>b.md=e.target.innerText});
        node.innerHTML = inline(b.md);
        break;
      }
      case 'stats': {
        const grid = el('div', {class:'stats-grid'});
        (b.items || []).forEach((s, i) => {
          grid.appendChild(el('div', {class:'stat'},
            el('div', {class:'v', contenteditable:'true', oninput:(e)=>s.value=e.target.innerText}, s.value),
            el('div', {class:'l', contenteditable:'true', oninput:(e)=>s.label=e.target.innerText}, s.label)));
        });
        grid.appendChild(el('div', {class:'stat', style:'cursor:pointer; display:flex; align-items:center; justify-content:center; color:var(--t-muted);',
          onclick: () => { b.items.push({value:'0', label:'label'}); renderAllCards(); queueSave(); }}, '+ stat'));
        node = el('div', {class:'blk'}, grid);
        break;
      }
      case 'image': {
        const fig = el('figure');
        if (b.src && b.src.startsWith('data:image/')) fig.appendChild(el('img', {src:b.src, alt:b.alt||''}));
        if (b.caption) fig.appendChild(el('figcaption', {contenteditable:'true', oninput:(e)=>b.caption=e.target.innerText}, b.caption));
        node = el('div', {class:'blk'}, fig);
        break;
      }
      case 'divider':
      default:
        node = el('div', {class:'blk'}, el('div', {class:'divider-line'}));
    }
    wrap.appendChild(node);
    return wrap;
  }

  function inline(md) {
    // escape then apply inline markdown → HTML
    let s = esc(md);
    s = s.replace(/`([^`]+)`/g, '<code>$1</code>');
    s = s.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
    s = s.replace(/(^|[^*])\*([^*\s][^*]*)\*(?!\*)/g, '$1<em>$2</em>');
    return s;
  }

  function blockCmd(cmd, b, card) {
    const i = card.blocks.indexOf(b);
    if (!cmd.startsWith('ai-')) snapshot();
    if (cmd === 'up' && i > 0) { [card.blocks[i-1],card.blocks[i]] = [card.blocks[i],card.blocks[i-1]]; }
    else if (cmd === 'down' && i < card.blocks.length-1) { [card.blocks[i+1],card.blocks[i]] = [card.blocks[i],card.blocks[i+1]]; }
    else if (cmd === 'delete') { card.blocks.splice(i,1); }
    else if (cmd.startsWith('ai-')) {
      const action = cmd.slice(3);
      runRewrite(b, card, action);
      return;
    } else return;
    renderAllCards(); queueSave();
  }

  function moveCard(idx, dir) {
    const cards = state.doc.document.cards;
    const j = idx + dir;
    if (j < 0 || j >= cards.length) return;
    [cards[j], cards[idx]] = [cards[idx], cards[j]];
    renderAllCards(); queueSave();
  }

  async function runRewrite(b, card, action) {
    const text = b.md || b.text || (b.items ? b.items.join(' ') : '');
    if (!text) return toastErr('Nothing to rewrite here.');
    toast('AI rewriting…');
    try {
      await sse('/api/ai/rewrite', {action, selection:text, context: state.doc.title}, ({name, data}) => {
        if (name === 'error') { toastErr(data.message); }
        if (name === 'delta') { b._accum = (b._accum || '') + data.text; }
        if (name === 'done') {
          const out = b._accum || '';
          if (action === 'bulletize') {
            const items = out.split('\n').map(l => l.replace(/^[-\d.\s]+/, '').trim()).filter(Boolean);
            if (b.items) { b.items.splice(0, b.items.length, ...items); }
          } else {
            if (b.md !== undefined) b.md = out;
            if (b.text !== undefined) b.text = out;
          }
          delete b._accum;
          renderAllCards(); queueSave();
        }
      });
    } catch (e) { toastErr(e.message); }
  }

  async function runCardGeneration(cards, tone, visuals) {
    state.generating = true;
    const canvas = $('#canvas');
    // show placeholders for each pending card
    state.doc.document.cards = cards.map(c => ({id: crypto.randomUUID(), layout:c.layout || 'title-body', blocks:[], notes:''}));
    renderAllCards();
    state.cardEls.forEach(elx => {
      const inner = elx.querySelector('.card-inner');
      if (inner) inner.innerHTML = `<div class="placeholder-gen"><span class="spinner"></span><span>Generating…</span></div>`;
    });

    let currentIdx = 0;
    let currentBlocksText = {};
    const ctrl = new AbortController();

    try {
      await sse('/api/ai/cards', {
        doc_id: state.doc.id,
        theme: state.doc.theme,
        generate_visuals: !!visuals,
        cards: cards,
        tone: tone || 'professional',
        kind_override: state.doc.kind,
        title: state.doc.title,
        subtitle: state.doc.document.subtitle,
      }, ({name, data}) => {
        if (name === 'card_start') {
          currentIdx = data.index;
          const elx = state.cardEls[data.index];
          if (elx) {
            const ph = elx.querySelector('.placeholder-gen');
            if (ph) ph.innerHTML = `<span class="spinner"></span><span>Writing “${esc(data.title)}”…</span>`;
          }
        }
        if (name === 'delta') {
          const elx = state.cardEls[data.index];
          if (elx) {
            currentBlocksText[data.index] = (currentBlocksText[data.index] || '') + data.text;
            const ph = elx.querySelector('.placeholder-gen');
            if (ph) {
              // streamed plain text preview
              const t = currentBlocksText[data.index];
              ph.innerHTML = '';
              ph.appendChild(el('div', {class:'caret-blink', style:'white-space:pre-wrap; font-size:.95rem; line-height:1.6;'}, t));
            }
          }
        }
        if (name === 'card_done') {
          const idx = data.index;
          const text = (currentBlocksText[idx] || '').trim();
          const card = state.doc.document.cards[idx];
          if (card) {
            card.blocks = parseMdToBlocks(text);
            card.layout = data.layout || card.layout;
          }
          const elx = state.cardEls[idx];
          if (elx && card) elx.replaceWith(renderCard(card, idx));
        }
        if (name === 'visual_done') {
          // server persisted it; refetch after finish instead of patching now
        }
        if (name === 'card_error') {
          toastErr(data.message || 'Card generation failed');
        }
        if (name === 'visual_error') {
          // decorative fallback is used server-side; not fatal
        }
        if (name === 'done') {
          toast('Draft generated', 'ok');
        }
      }, ctrl.signal);
    } catch (e) {
      toastErr('Generation stopped: ' + e.message);
    } finally {
      state.generating = false;
      // Re-fetch so AI visuals (stored server-side) show up.
      try {
        const fresh = await api(`/api/docs/${state.doc.id}`);
        state.doc.document = fresh.document;
        renderAllCards();
        await saveNow();
      } catch (_) {}
    }
  }

  async function generateSingleCard(idx) {
    const card = state.doc.document.cards[idx];
    const elx = state.cardEls[idx];
    const inner = elx.querySelector('.card-inner');
    if (inner) inner.innerHTML = `<div class="placeholder-gen"><span class="spinner"></span><span>Generating…</span></div>`;
    const outline = {
      title: card.blocks.find(b => b.type === 'heading')?.text || state.doc.title,
      points: ['Write useful content for this card'],
      layout: card.layout,
      visual: '',
    };
    try {
      await sse('/api/ai/cards', {
        doc_id: state.doc.id, theme: state.doc.theme, generate_visuals: false,
        cards: [outline], tone: 'professional', kind_override: state.doc.kind,
        title: state.doc.title, subtitle: state.doc.document.subtitle,
      }, ({name, data}) => {
        if (name === 'delta') {
          const ph = elx.querySelector('.placeholder-gen');
          if (ph) {
            const t = (elx._g = (elx._g || '') + data.text);
            ph.innerHTML = '';
            ph.appendChild(el('div', {class:'caret-blink', style:'white-space:pre-wrap; font-size:.95rem; line-height:1.6;'}, t));
          }
        }
        if (name === 'card_done') {
          const text = (elx._g || '').trim();
          card.blocks = parseMdToBlocks(text);
          card.layout = data.layout || card.layout;
          elx.replaceWith(renderCard(card, idx));
          delete elx._g;
        }
        if (name === 'error' || name === 'card_error') toastErr(data.message || 'Generation failed');
      });
    } catch (e) { toastErr(e.message); }
  }

  // Minimal markdown→blocks parser (mirrors server parse_document)
  function parseMdToBlocks(md) {
    const blocks = [];
    let list = null;
    const flush = () => { if (list) { blocks.push(list); list = null; } };
    for (const raw of md.split('\n')) {
      const t = raw.trim();
      if (!t) { flush(); continue; }
      let m;
      if ((m = t.match(/^### (.+)/))) { flush(); blocks.push({type:'heading', level:3, text:m[1]}); }
      else if ((m = t.match(/^## (.+)/))) { flush(); blocks.push({type:'heading', level:2, text:m[1]}); }
      else if ((m = t.match(/^# (.+)/))) { flush(); blocks.push({type:'heading', level:1, text:m[1]}); }
      else if ((m = t.match(/^- (.+)/))) {
        if (!list || list.type !== 'bullets') { flush(); list = {type:'bullets', items:[]}; }
        list.items.push(m[1]);
      } else if ((m = t.match(/^\d+\. (.+)/))) {
        if (!list || list.type !== 'numbered') { flush(); list = {type:'numbered', items:[]}; }
        list.items.push(m[1]);
      } else if ((m = t.match(/^> (.+)/))) { flush(); blocks.push({type:'quote', text:m[1], attribution:''}); }
      else if ((m = t.match(/^\*\*([^*]+)\*\*\s+(.+)/))) { flush(); blocks.push({type:'stats', items:[{value:m[1], label:m[2]}]}); }
      else if (t === '---') { flush(); blocks.push({type:'divider'}); }
      else { flush(); blocks.push({type:'paragraph', md:t}); }
    }
    flush();
    return blocks;
  }

  // ---------- undo / redo ----------
  // Snapshot once per logical edit. Structural edits call snapshot() before
  // mutating; typing edits are captured once per focus burst.
  let lastSnapshotAt = 0;
  let typingFocusCaptured = false;
  function snapshot() {
    if (!state.doc) return;
    state.undoStack.push(JSON.stringify(state.doc.document));
    if (state.undoStack.length > 60) state.undoStack.shift();
    state.redoStack = [];
    lastSnapshotAt = Date.now();
  }
  function restoreDoc(json) {
    if (!state.doc || !json) return;
    state.restoring = true;
    state.doc.document = JSON.parse(json);
    if (state.view === 'editor') {
      renderAllCards();
      queueSave();
    }
    state.restoring = false;
  }
  function undo() {
    if (!state.doc || !state.undoStack.length) return;
    state.redoStack.push(JSON.stringify(state.doc.document));
    restoreDoc(state.undoStack.pop());
  }
  function redo() {
    if (!state.doc || !state.redoStack.length) return;
    state.undoStack.push(JSON.stringify(state.doc.document));
    restoreDoc(state.redoStack.pop());
  }

  // ---------- autosave ----------
  // Fallback snapshot for edits that don't go through an explicit snapshot call
  // (e.g. typing). Group bursts: at most one snapshot per ~1.2s of activity.
  function autoSnapshotForTyping() {
    if (state.restoring || typingFocusCaptured) return;
    if (Date.now() - lastSnapshotAt < 1200) return;
    typingFocusCaptured = true;
    snapshot();
  }
  // Content-editable focus is the user's intent to edit: capture the pre-edit
  // state (document-level delegation covers all current and future editors).
  document.addEventListener('focusin', (e) => {
    if (!e.target.closest || !e.target.closest('.canvas')) return;
    typingFocusCaptured = false;
    autoSnapshotForTyping();
  });

  let saveTimer = null;
  function queueSave() {
    if (state.view === 'editor') autoSnapshotForTyping();
    const st = $('#save-state');
    if (st) st.textContent = 'Saving…';
    clearTimeout(saveTimer);
    saveTimer = setTimeout(saveNow, 700);
  }
  async function saveNow() {
    clearTimeout(saveTimer);
    saveTimer = null;
    if (!state.doc || state.view !== 'editor') return;
    try {
      const r = await api(`/api/docs/${state.doc.id}`, {method:'PATCH', body: JSON.stringify({
        title: state.doc.title,
        data: state.doc.document,
        kind: state.doc.kind,
        theme: state.doc.theme,
      })});
      const st = $('#save-state');
      if (st) st.textContent = 'Saved';
    } catch (e) {
      const st = $('#save-state');
      if (st) st.textContent = 'Save failed';
      toastErr('Autosave failed: ' + e.message);
    }
  }
  function onCanvasScroll() {}

  // ---------- right panel ----------
  function togglePanel(which) {
    if (state.panel === which) { state.panel = null; }
    else state.panel = which;
    renderPanel(state.panel);
  }

  function renderPanel(which) {
    const panel = $('#right-panel');
    if (!panel) return;
    if (!which) { panel.style.display = 'none'; return; }
    panel.style.display = 'flex';
    panel.style.flexDirection = 'column';
    panel.innerHTML = '';

    const tabs = el('div', {class:'panel-tabs'});
    for (const [id, label] of [['ai','AI Chat'],['theme','Theme'],['export','Export'],['share','Share'],['analytics','Analytics']]) {
      tabs.appendChild(el('button', {class: which===id ? 'active' : '', onclick: () => { state.panel = id; renderPanel(id); }}, label));
    }
    panel.appendChild(tabs);
    const body = el('div', {class:'panel-body'});
    panel.appendChild(body);

    if (which === 'ai') renderAiPanel(body);
    else if (which === 'theme') renderThemePanel(body);
    else if (which === 'export') renderExportPanel(body);
    else if (which === 'share') renderSharePanel(body);
    else if (which === 'analytics') renderAnalyticsPanel(body);
  }

  function renderAiPanel(body) {
    const box = el('div', {class:'chat-box'});
    const log = el('div', {class:'chat-log'});
    for (const m of state.chat) {
      log.appendChild(el('div', {class:`chat-msg ${m.role === 'user' ? 'user' : 'ai'}`}, m.content));
    }
    box.appendChild(log);
    const input = el('textarea', {placeholder:'Ask AI to help with this document…', id:'chat-input'});
    const sendBtn = el('button', {class:'btn primary small', onclick: async () => {
      const q = input.value.trim();
      if (!q) return;
      state.chat.push({role:'user', content:q});
      input.value = '';
      renderAiPanel(body);
      let answer = '';
      const log2 = $('#right-panel .chat-log');
      try {
        await sse('/api/ai/chat', {
          doc_title: state.doc.title,
          doc_text: state.doc.document.cards.map(c => c.blocks.map(b => b.md || b.text || (b.items||[]).join(', ')).join('\n')).join('\n\n').slice(0, 6000),
          history: state.chat.slice(0, -1).map(m => ({role: m.role === 'user' ? 'user' : 'assistant', content: m.content})),
          question: q,
        }, ({name, data}) => {
          if (name === 'delta') {
            answer += data.text;
            state.chat[state.chat.length-1] = {role:'assistant', content:answer};
            // update last bubble
            const msgs = $$('.chat-msg', body);
            if (msgs.length) msgs[msgs.length-1].textContent = answer;
          }
          if (name === 'error') toastErr(data.message);
        });
      } catch (e) { toastErr(e.message); }
      renderAiPanel(body);
    }}, 'Send');
    box.appendChild(el('div', {class:'chat-input-row'}, input, sendBtn));
    body.appendChild(box);
    log.scrollTop = log.scrollHeight;
  }

  function renderThemePanel(body) {
    // Prefer full theme data from /api/ai/status (includes the editorial theme).
    const fallbackThemes = [
      {id:'aurora', name:'Aurora', colors:{accent1:'#6d5ef2', accent2:'#22b8cf', bg:'#f6f7fb'}},
      {id:'midnight', name:'Midnight', colors:{accent1:'#7c8cff', accent2:'#38d9c0', bg:'#0e1220'}},
      {id:'sunset', name:'Sunset', colors:{accent1:'#f4633a', accent2:'#ffb020', bg:'#fff7f0'}},
      {id:'botanical', name:'Botanical', colors:{accent1:'#2f7d4f', accent2:'#88b04b', bg:'#f2f7ef'}},
      {id:'notebook', name:'Notebook', colors:{accent1:'#e6635c', accent2:'#4f9cf9', bg:'#fbf8f1'}},
      {id:'blueprint', name:'Blueprint', colors:{accent1:'#4cc9f0', accent2:'#f4d35e', bg:'#0b2545'}},
      {id:'graphite', name:'Graphite', colors:{accent1:'#e8e8e8', accent2:'#b8b8bd', bg:'#141414'}},
      {id:'monochrome', name:'Monochrome', colors:{accent1:'#111111', accent2:'#555555', bg:'#fafafa'}},
      {id:'editorial', name:'Warm Editorial', colors:{accent1:'#8a6b3d', accent2:'#b08d57', bg:'#dcceb9'}},
    ];
    const themes = (Array.isArray(state.themes) && state.themes.length > 1) ? state.themes : fallbackThemes;
    const list = el('div', {class:'theme-list'});
    for (const t of themes) {
      const c = t.colors || {};
      const swatch = t.bg || c.bg || '#f6f7fb';
      const text = c.text || (t.dark ? '#eef1fa' : '#1a1d29');
      const item = el('div', {class:`theme-item ${state.doc.theme === t.id ? 'active' : ''}`,
        style:`background:${c.surface || '#fff'}; color:${text};`,
        onclick: () => {
          state.doc.theme = t.id;
          queueSave();
          renderAllCards();
          renderThemePanel(body);
        }},
        el('div', {style:`height:26px; border-radius:6px; background:linear-gradient(135deg, ${c.accent1 || '#6d5ef2'}, ${c.accent2 || '#22b8cf'}); margin-bottom:8px;`}),
        el('div', {class:'tn'}, t.name),
        el('div', {class:'td'}, swatch));
      list.appendChild(item);
    }
    body.appendChild(el('div', {class:'panel-section'}, el('h4', {}, 'Themes'), list));

    const sv = state.doc.document.visual_style;
    const styleSel = el('select', {style:'width:100%; background:var(--surface); border:1px solid var(--line); border-radius:10px; color:var(--text); padding:10px;',
      onchange: (e) => { state.doc.document.visual_style = e.target.value; queueSave(); }},
      ...['illustration','abstract','icons','none'].map(s => el('option', {value:s, selected: sv===s ? 'selected':null}, s)));
    body.appendChild(el('div', {class:'panel-section'}, el('h4', {}, 'AI visual style for future cards'), styleSel));

    body.appendChild(el('div', {class:'panel-section'}, el('h4', {}, 'Card layout'),
      el('div', {style:'color:var(--muted); font-size:.85rem;'}, 'Use the layout selector in each card toolbar to change its layout.')));

    body.appendChild(el('div', {class:'panel-section'}, el('h4', {}, 'Document settings'),
      el('button', {class:'btn small', onclick: () => { state.doc.document.visual_style = 'illustration'; toast('AI visuals re-enabled for new cards'); }}, 'Illustration style'),
      el('button', {class:'btn small', style:'margin-left:6px', onclick: () => { state.doc.document.visual_style = 'none'; }}, 'No visuals'),
    ));
  }

  function renderExportPanel(body) {
    const formats = [
      ['pptx','PowerPoint','.pptx'],['docx','Word','.docx'],['pdf','PDF','.pdf'],
      ['html','Web page','.html'],['md','Markdown','.md'],['json','JSON','.json'],
    ];
    const list = el('div', {class:'exp-list'});
    for (const [fmt, label, ext] of formats) {
      const btn = el('button', {class:'btn exp-btn', onclick: async () => {
        btn.disabled = true;
        try {
          await saveNow();
          const res = await fetch(`/api/docs/${state.doc.id}/export/${fmt}`);
          if (!res.ok) throw new Error((await res.json()).message || res.statusText);
          const blob = await res.blob();
          const a = document.createElement('a');
          a.href = URL.createObjectURL(blob);
          a.download = `${state.doc.title || 'export'}${ext}`;
          a.click();
          URL.revokeObjectURL(a.href);
          toast(`${label} exported`, 'ok');
        } catch (e) { toastErr(e.message); }
        btn.disabled = false;
      }}, el('span', {}, label), el('span', {class:'ext'}, ext));
      list.appendChild(btn);
    }
    body.appendChild(el('div', {class:'panel-section'}, el('h4', {}, 'Download'), list));
    body.appendChild(el('div', {style:'font-size:.78rem; color:var(--muted); margin-top:12px;'}, 'PPTX/DOCX/PDF are generated natively by the Rust engine — no external tools needed.'));
  }

  async function renderSharePanel(body) {
    const share = state.doc.share || {};
    const url = share.slug ? `${location.origin}/s/${share.slug}` : '';
    const toggle = el('button', {class:`btn ${share.enabled ? 'danger' : 'primary'} small`, onclick: async () => {
      try {
        const r = await api(`/api/docs/${state.doc.id}/share`, {method:'POST', body: JSON.stringify({enabled: !share.enabled})});
        state.doc.share = {enabled: r.enabled, slug: r.slug};
        renderSharePanel(body);
        toast(r.enabled ? 'Public link enabled' : 'Link disabled');
      } catch (e) { toastErr(e.message); }
    }}, share.enabled ? 'Disable public link' : 'Create public link');
    body.appendChild(el('div', {class:'panel-section'},
      el('h4', {}, 'Publish as webpage'),
      el('div', {style:'color:var(--muted); font-size:.85rem; margin-bottom:10px;'}, 'Anyone with the link can view — your server stays on this machine.'),
      toggle,
      ...(url ? [
        el('div', {class:'share-row'},
          el('div', {class:'share-url', title:url}, url),
          el('button', {class:'btn small', onclick: () => { navigator.clipboard.writeText(url); toast('Link copied', 'ok'); }}, 'Copy'),
          el('button', {class:'btn small', onclick: () => window.open(url, '_blank')}, 'Open')),
      ] : []),
    ));
  }

  async function renderAnalyticsPanel(body) {
    body.innerHTML = '<div style="color:var(--muted)">Loading…</div>';
    try {
      const a = await api(`/api/docs/${state.doc.id}/analytics`);
      body.innerHTML = '';
      body.appendChild(el('div', {class:'panel-section'},
        el('h4', {}, 'Engagement'),
        el('div', {class:'stat-line'}, el('span', {}, 'Views'), el('b', {}, String(a.views))),
        el('div', {class:'stat-line'}, el('span', {}, 'Unique visitors'), el('b', {}, String(a.unique_visitors))),
        el('div', {class:'stat-line'}, el('span', {}, 'Exports'), el('b', {}, String(a.exports))),
      ));
      const spark = el('div', {class:'spark'});
      const max = Math.max(1, ...(a.daily||[]).map(d => d.views));
      for (const d of (a.daily||[])) {
        spark.appendChild(el('div', {class:'bar', style:`height:${Math.round(8 + 52 * d.views / max)}px;`, title:`${d.day}: ${d.views} views`}));
      }
      body.appendChild(el('div', {class:'panel-section'}, el('h4', {}, 'Last 30 days'), spark));
    } catch (e) { body.innerHTML = ''; body.appendChild(el('div', {style:'color:var(--danger)'}, e.message)); }
  }

  // ---------- present mode ----------
  function presentMode() {
    const cards = state.doc.document.cards;
    if (!cards.length) return toastErr('No cards to present yet.');
    let idx = 0;
    const overlay = el('div', {class:'present'});
    const tvars = themeVars(state.doc.theme);
    const card = el('div', {class:'p-card'});
    applyVars(card, tvars);
    const nav = el('div', {class:'p-nav'},
      el('button', {class:'btn icon', onclick: () => { idx = Math.max(0, idx-1); draw(); }}, '←'),
      el('span', {class:'p-counter', id:'p-counter'}, ''),
      el('button', {class:'btn icon', onclick: () => { idx = Math.min(cards.length-1, idx+1); draw(); }}, '→'),
      el('button', {class:'btn icon', onclick: close}, '✕ Esc'),
    );
    function draw() {
      card.innerHTML = '';
      const c = cards[idx];
      const isFirst = idx === 0;
      const title = c.blocks.find(b => b.type === 'heading');
      if (isFirst) {
        const h = el('h1'); h.textContent = title ? title.text : state.doc.title; card.appendChild(h);
        if (state.doc.document.subtitle) {
          const p = el('p'); p.style.color = 'var(--t-muted)'; p.style.fontSize = '1.3rem'; p.textContent = state.doc.document.subtitle;
          card.appendChild(p);
        }
      }
      for (const b of c.blocks) {
        if (isFirst && b === title) continue;
        card.appendChild(renderBlock(b, c));
      }
      if (c.visual) card.appendChild(el('div', {class:'p-visual', html: c.visual}));
      $('#p-counter').textContent = `${idx+1} / ${cards.length}`;
    }
    function close() { overlay.remove(); document.removeEventListener('keydown', onKey); }
    function onKey(e) {
      if (e.key === 'Escape') close();
      if (e.key === 'ArrowRight' || e.key === ' ') { idx = Math.min(cards.length-1, idx+1); draw(); }
      if (e.key === 'ArrowLeft') { idx = Math.max(0, idx-1); draw(); }
    }
    document.addEventListener('keydown', onKey);
    overlay.appendChild(card);
    overlay.appendChild(nav);
    document.body.appendChild(overlay);
    draw();
  }

  // ---------- boot ----------
  document.addEventListener('DOMContentLoaded', boot);
  return {state, go, api};
})();
