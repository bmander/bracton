/* The plane: every official page of a title laid out in rows on one surface, to pan and zoom, with a
   sheet of Bracton laid beside each page that has an encoded passage.

   window.CODE (data.js, written by site/builder) names the title's parts, the Bracton blocks and where the
   passages they cite are printed. The pages themselves come from two places: pictures of them, many to
   a file, while they are small; and the official PDF, a few pages to a file, drawn here by pdf.js once
   they are large enough to read. */
(function () {
  'use strict';

  const C = window.CODE;
  const STUBS = new Set(C.stubs || []);                    // words whose law is not encoded yet
  const PW = 850, PH = PW * C.points[1] / C.points[0];      // a page, in the units used here
  const GX = 90, GY = 130, BREAK = 320, COLS = C.cols || 76; // between pages and rows; more above a subtitle
  const SHEET = PW, CODE_FS = 12.5, CODE_LH = 17.5, CODE_L = 50, CODE_R = 40;    // a sheet of Bracton is a page wide
  const SERIF = '"Source Serif 4", "Iowan Old Style", Georgia, serif';
  const SANS = '"IBM Plex Sans", "Helvetica Neue", Arial, sans-serif';
  const MONO = '"IBM Plex Mono", ui-monospace, Menlo, Consolas, monospace';
  const PRINT = '"Century Schoolbook", "New Century Schoolbook", "TeX Gyre Schola", Georgia, serif';   // near enough the code's own face
  const FONTS = { code: `400 ${CODE_FS}px ${MONO}`, codeBold: `600 ${CODE_FS}px ${MONO}`, codeItalic: `italic 400 ${CODE_FS}px ${MONO}` };   // loaded before the first sheet is set
  const PDFJS = 'https://cdnjs.cloudflare.com/ajax/libs/pdf.js/3.11.174/';
  const READ = [512, 1024, 2048];                           // the widths a page is drawn at from the PDF

  // ---- Bracton, coloured the way the editor grammar colours it

  const WORDS = new Set(('rule table fact term judgment event answer public use types document row when where not and or of for by ' +
    'attested defined otherwise unencoded overrides disapplies cites source sum min max count latest marginal over above contradiction exclusive asks each').split(' '));
  const TOKEN = /(#.*$)|("(?:[^"]|"")*")|([A-Za-z_][\w]*)|(\s+)|(.)/g;

  function tokens(line, first, concludes) {
    const out = [];
    let m, labelNext = false, i = 0;
    TOKEN.lastIndex = 0;
    while ((m = TOKEN.exec(line))) {
      const kind = m[1] ? 'com' : m[2] ? 'str' : m[3] && WORDS.has(m[3]) ? 'kw' : '';
      if (labelNext && !m[4]) {                       // what follows `rule`, `table` or `cites`, up to the space
        const end = line.indexOf(' ', m.index);
        const label = m[2] ? m[0] : line.slice(m.index, end < 0 ? line.length : end);
        out.push({ t: label, k: m[2] ? 'str' : 'label' });
        TOKEN.lastIndex = m.index + label.length;
        labelNext = false;
        continue;
      }
      if (m[3] === 'cites' || (first && i === 0 && (m[3] === 'rule' || m[3] === 'table'))) labelNext = true;
      const head = concludes && i <= 1 && m[3] && m[3].toLowerCase() === concludes;    // the name the block concludes or declares
      const stub = m[3] && STUBS.has(m[3]);        // law not encoded: drawn as an error, wherever it is written
      if (!m[4]) i++;
      out.push({ t: m[0], k: stub ? 'stub' : head ? 'head' : kind });
    }
    return out;
  }

  /** The kind of ink for each character of a line of a block. */
  function inked(b, n) {
    const names = n === 0 ? b.declares : n === b.concludedOn ? b.concludes : null, out = [];
    for (const tok of tokens(b.lines[n], n === 0, names)) for (let i = 0; i < tok.t.length; i++) out.push(tok.k);
    return out;
  }

  // ---- the parts, the passages and the blocks

  const N = C.pages;
  const parts = C.parts.map((p, i) => Object.assign({ index: i }, p));
  const partOf = new Uint16Array(N);
  parts.forEach((p, i) => {
    const end = i + 1 < parts.length ? parts[i + 1].page : N + 1;
    p.pages = end - p.page;
    for (let s = p.page - 1; s < end - 1; s++) partOf[s] = i;
  });
  const passages = C.passages.map((p, i) => ({ id: i, sec: p.sec, cite: p.cite, wash: p.wash, slot: p.wash[0][0], blocks: [] }));
  const onPage = new Map();                     // slot -> the rectangles printed on it
  const printed = slot => { if (!onPage.has(slot)) onPage.set(slot, { wash: [], phrase: [] }); return onPage.get(slot); };
  for (const p of passages) for (const r of p.wash) printed(r[0]).wash.push({ r, p });
  const blocks = [];
  C.files.forEach(file => file.blocks.forEach(b => {
    b.id = blocks.length;
    b.file = file;
    b.lines = b.code.split('\n');
    b.passages = [];
    for (const link of b.links) {
      // a link to law the site does not print has no passage, only where the law is published
      link.passage = link.p === undefined ? null : passages[link.p];
      if (!link.passage) continue;
      if (!b.passages.includes(link.passage)) b.passages.push(link.passage);
      if (!link.passage.blocks.includes(b.id)) link.passage.blocks.push(b.id);
      // the words a cite quotes, on whatever page they are printed: a passage that runs over a
      // page break may be washed on the one page only, its words quoted from both
      for (const r of link.phrase || []) printed(r[0]).phrase.push({ r, link });
    }
    b.ink = [];
    b.home = b.passages.length ? Math.min(...b.passages.map(p => p.slot)) : -1;
    blocks.push(b);
  }));
  // A block that cites nothing (a declaration, a rule that only helps) lies with the next block of
  // its file that does, or after the last.
  for (const file of C.files) {
    const citing = file.blocks.filter(b => b.passages.length);
    for (const b of file.blocks) if (!b.passages.length) {
      b.with = citing.find(c => c.id > b.id) || citing[citing.length - 1] || null;
      b.home = b.with ? b.with.home : -1;
    }
  }

  // ---- where everything lies: pages in rows, a new row for each subtitle, a sheet after an encoded page

  // What in a block's text leads somewhere: a `cites` to the words it quotes, a label after
  // `overrides` to that rule, and a name to the rule or table that concludes it. For each line of
  // the block, the stretches of it that lead: { from, to, link } or { from, to, block }. A variable
  // leads nowhere, and is marked so that it lights wherever the block writes it: { from, to, variable }.
  const VARIABLE = /"(?:[^"]|"")*"|(?<![\p{L}\p{N}_:])(?<!\d-)(\p{Lu}[\p{L}\p{N}_]*)(?!\s*\()/gu;
  function variables(code, out) {
    let m;
    VARIABLE.lastIndex = 0;
    while ((m = VARIABLE.exec(code))) if (m[1]) out.push({ from: m.index, to: m.index + m[1].length, variable: m[1] });
  }
  /** A line without its comment. */
  function uncommented(text) {
    let quoted = false;
    for (let i = 0; i < text.length; i++) {
      if (text[i] === '"') quoted = !quoted;
      else if (text[i] === '#' && !quoted) return text.slice(0, i);
    }
    return text;
  }
  const FUNCTIONS = new Set(('max min cents dollars whole minor unit_of year next_month month month_end add_months ' +
    'quarter_start quarter_end quarter_of month_of start end day nearest floor ceiling weekday').split(' '));
  const SETTING = new Set(['overrides', 'disapplies', 'waivable', 'source', 'cites', 'from', 'until']);
  const concludes = new Map(), labelled = new Map(), declared = new Map();
  const firstWord = text => text.trim().split(/\s+/)[0];
  for (const b of blocks) {
    const kind = firstWord(b.lines[0]), label = b.lines[0].trim().split(/\s+/)[1];
    if (kind === 'contradiction' || kind === 'exclusive') continue;      // it concludes and declares nothing
    if (kind !== 'rule' && kind !== 'table') {            // a fact, a term, a judgment: what the name means
      const named = /^\w+\s+([A-Za-z_]\w*)\s*\(/.exec(b.lines[0]);
      if (named) { b.declares = named[1].toLowerCase(); declared.set(b.declares, b); }
      continue;
    }
    if (!labelled.has(label)) labelled.set(label, b);
    const head = b.lines.slice(1).find(l => !SETTING.has(firstWord(l)));
    const m = head && firstWord(head) !== 'when' && /^\s*([A-Za-z_]\w*)\s*\(/.exec(head);
    if (m) {
      b.concludes = m[1].toLowerCase();
      b.concludedOn = b.lines.indexOf(head);
      if (!concludes.has(b.concludes)) concludes.set(b.concludes, []);
      concludes.get(b.concludes).push(b);
    }
  }
  const usedBy = new Map();                     // name -> the blocks that read it, each with the first line that does
  const definedBy = name => [declared.get(name), ...(concludes.get(name) || [])].filter(Boolean);
  for (const b of blocks) {
    b.leads = b.lines.map((text, n) => {
      const out = [];
      if (n === 0) {
        const at = b.declares ? text.toLowerCase().indexOf(b.declares + '(') : -1;
        if (at >= 0) out.push({ from: at, to: at + b.declares.length, name: b.declares, defines: true });
        if (b.declares) variables(uncommented(text), out);       // a rule's or a table's first line is its label
        return out;
      }
      const code = uncommented(text);
      let m;
      const marks = [], word = /"(?:[^"]|"")*"|[^\s"]+/g;
      while ((m = word.exec(code))) if (m[0] === 'cites') marks.push(m.index);
      const links = b.links.filter(l => l.line === n);
      marks.forEach((at, i) => {
        const end = i + 1 < marks.length ? marks[i + 1] : code.length;
        if (links[i]) out.push({ from: at, to: at + code.slice(at, end).trimEnd().length, link: links[i] });
      });
      const first = firstWord(code), stop = marks.length ? marks[0] : code.length;
      if (first === 'overrides' || first === 'disapplies') {
        const label = /\S+/g;
        label.lastIndex = code.indexOf(first) + first.length;
        while ((m = label.exec(code)) && m[0] !== 'for') {
          const target = labelled.get(m[0]);
          if (target && target !== b) out.push({ from: m.index, to: m.index + m[0].length, block: target });
        }
      }
      const name = /"(?:[^"]|"")*"|([A-Za-z_]\w*)\s*\(/g;
      while ((m = name.exec(code)) && m.index < stop) {
        if (!m[1] || FUNCTIONS.has(m[1].toLowerCase())) continue;
        const called = m[1].toLowerCase(), defines = called === b.concludes && n === b.concludedOn;
        if (!defines) {
          if (!usedBy.has(called)) usedBy.set(called, []);
          if (!usedBy.get(called).some(u => u.block === b)) usedBy.get(called).push({ block: b, line: n });
        }
        out.push({ from: m.index, to: m.index + m[1].length, name: called, defines });
      }
      if (first !== 'overrides' && first !== 'disapplies') variables(code.slice(0, stop), out);
      return out;
    });
  }

  /** Whether a name leads anywhere but the block it is written in. */
  const leadsOn = (name, b) => definedBy(name).some(d => d !== b) || (usedBy.get(name) || []).some(u => u.block !== b);
  /** A block in a few words, for a list: what it is, its label or name, its gloss and the page it lies beside. */
  function described(b, line, here) {
    const [kind, second] = b.lines[0].trim().split(/\s+/);
    const gloss = /"((?:[^"]|"")*)"/.exec(b.lines[0]) || /^\s*"((?:[^"]|"")*)"/.exec(b.lines[1] || '');
    return { block: b, line: line || 0, kind, label: b.declares || second, gloss: gloss ? gloss[1].replace(/""/g, '"') : '',
             page: b.home + 1, here: b === here };
  }

  // The Bracton for a page, set on as many sheets as it takes: each block beside the passage it
  // cites where there is room, and onto the next sheet where there is not.
  const CW = CODE_FS * 0.6;                     // the advance of the code face
  const TOP = 104, FOOT = PH - 60, GAP = CODE_LH * 0.9;
  const composed = new Map();                   // slot -> its sheets, each { blocks: [{ block, y, h, lines, again }] }
  (function () {
    const perLine = Math.floor((SHEET - CODE_L - CODE_R) / CW), waiting = new Map();
    const set = b => {
      const lines = [];
      b.lines.forEach((text, n) => {
        let rest = text, first = true, from = 0, pad = 0;       // where in `text` this line starts, after `pad` spaces
        const hang = ' '.repeat(Math.min(8, text.length - text.trimStart().length + 4));
        while (rest.length > perLine) {
          let cut = rest.lastIndexOf(' ', perLine);
          if (cut < 20) cut = perLine;
          lines.push({ t: rest.slice(0, cut), n, first: first && n === 0, from, pad });
          const tail = rest.slice(cut), kept = tail.trimStart();
          from += cut - pad + tail.length - kept.length;
          pad = hang.length;
          rest = hang + kept;
          first = false;
        }
        lines.push({ t: rest, n, first: first && n === 0, from, pad });
      });
      return lines;
    };
    const wanted = new Map();                   // a citing block -> how far down its home page its words are
    for (const b of blocks) {
      const seen = new Set();
      for (const p of b.passages) {
        if (seen.has(p.slot)) continue;
        seen.add(p.slot);
        const lines = set(b), here = b.passages.filter(q => q.slot === p.slot), again = p.slot !== b.home;
        const want = Math.min(...here.map(q => q.wash[0][2])) - CODE_LH * 0.3;
        if (!again) wanted.set(b, want);
        if (!waiting.has(p.slot)) waiting.set(p.slot, []);
        waiting.get(p.slot).push({ block: b, want, lines, again, h: (lines.length + (again ? 1 : 0)) * CODE_LH });
      }
    }
    for (const b of blocks) if (b.with) {       // and those that cite nothing, beside the block they lie with
      const lines = set(b);
      waiting.get(b.home).push({ block: b, want: wanted.get(b.with), lines, again: false, h: lines.length * CODE_LH });
    }
    for (const [slot, items] of waiting) {
      items.sort((a, b) => a.want - b.want || a.block.id - b.block.id);
      const pages = [{ blocks: [] }];
      let y = TOP;
      for (const item of items) {
        let at = Math.max(y, pages.length === 1 ? item.want : TOP);
        if (at + item.h > FOOT) at = Math.max(y, FOOT - item.h);        // up, as far as there is room
        if (at + item.h > FOOT && y > TOP) { pages.push({ blocks: [] }); at = TOP; }
        item.y = at;
        pages[pages.length - 1].blocks.push(item);
        y = at + item.h + GAP;
      }
      composed.set(slot, pages);
    }
  })();

  const beside = new Map();                     // slot -> where the first of its sheets lies
  const wideness = s => composed.has(s) ? composed.get(s).length : 0;
  const xs = new Float64Array(N), ys = new Float64Array(N);
  const rows = [], groups = [];
  const W = COLS * (PW + GX) - GX;
  (function () {
    let x = 0, y = 0, sub = null, row = null, group = null;
    for (let s = 0; s < N; s++) {
      const part = parts[partOf[s]], count = wideness(s);
      const wide = PW + count * (GX + SHEET);
      if (part.sub !== sub || x + wide > W + 1) {
        if (row) y += PH + (part.sub !== sub ? BREAK : GY);
        x = 0;
        row = { y, from: s, to: s };
        rows.push(row);
      }
      if (part.sub !== sub) {
        sub = part.sub;
        group = { sub, name: sub ? C.subtitles[sub] : '', y0: y, rows: 0, lastY: -1 };
        groups.push(group);
      }
      xs[s] = x; ys[s] = y; row.to = s;
      x += PW + GX;
      if (count) { beside.set(s, x); x += count * (SHEET + GX); }
      if (y !== group.lastY) { group.rows++; group.lastY = y; }
      group.y1 = y + PH; group.lastX = x - GX;
    }
  })();
  const H = rows[rows.length - 1].y + PH;
  // A form, if the data names any, lies off to the right of the rows, level with the page it goes with,
  // two rows high: { id, page, x, y, w, h }; the ledgers the page adds lie beyond them
  const FORM_GAP = 4 * GX;
  const forms = (C.forms || []).map(f => Object.assign({}, f, { x: W + FORM_GAP, y: ys[f.page - 1], w: SHEET * 1.2, h: 2 * PH + GY }));
  const RIGHT = forms.length ? FORM_GAP + Math.max(...forms.map(f => f.w)) : 0;
  const TITLE = W * 0.046;                      // the height of the title's letters, on the plane
  const HEAD = TITLE * 0.3, HEAD_LH = HEAD * 1.18;   // a subtitle's name in the margin, and its lines
  const HEAD_GAP = PW * 0.6;                    // between the names and the pages
  const spread = s => PW + wideness(s) * (GX + SHEET);

  function create(canvas) {
    const ctx = canvas.getContext('2d');
    const sheets = new Map();                   // slot -> its sheets where they lie: { slot, k, x, y, blocks }
    for (const [slot, pages] of composed)
      sheets.set(slot, pages.map((page, k) => ({ slot, k, x: beside.get(slot) + k * (SHEET + GX), y: ys[slot], f: 1, blocks: page.blocks })));
    // The names of the subtitles, right justified in a margin left of the pages, level with the
    // first row of each. A name runs onto as many lines as its subtitle has room for beside it; the
    // margin is as narrow as lets every name fit.
    const heads = groups.filter(g => g.sub).map((g, i, all) => {
      const next = all[i + 1];
      return { g, room: Math.max(1, Math.floor(((next ? next.y0 : H + BREAK) - g.y0 - BREAK * 0.4) / HEAD_LH)) };
    });
    ctx.font = `600 100px ${SERIF}`;
    const across = text => ctx.measureText(text).width * HEAD / 100;
    function wrapped(name, width) {
      const lines = [];
      for (const word of name.split(' ')) {
        const last = lines.length ? lines[lines.length - 1] + ' ' + word : word;
        if (lines.length && across(last) <= width) lines[lines.length - 1] = last; else lines.push(word);
      }
      return lines;
    }
    let margin = Math.max(...heads.map(h => Math.max(...h.g.name.split(' ').map(across))));
    while (heads.some(h => wrapped(h.g.name, margin).length > h.room)) margin *= 1.05;
    for (const h of heads) h.lines = wrapped(h.g.name, margin);
    const MARGIN = margin * 1.08 + HEAD_GAP;    // a little over, for the font that loads later
    const bounds = { x: -MARGIN, y: -TITLE * 2.7, w: W + MARGIN + RIGHT, h: H + TITLE * 2.7 };
    const colors = {};
    const lit = { links: new Set(), lead: null, flash: null };   // the cites lit; what on a sheet is pointed at; a block just arrived at
    // What is searched for: the pattern; the pages the index says have hits; where on each page they
    // are, once its words have been read from the PDF (slot -> [rects of each hit], or a promise);
    // the blocks with hits, and where in each line set on a sheet; and the hit gone to last.
    const found = { re: null, on: new Set(), hits: new Map(), blocks: new Set(), lines: new WeakMap(), current: null, busy: 0 };
    const NONE = Object.freeze([]);
    // What is left to do, while it is shown: each block that is a stub, a rule or table whose law is
    // `unencoded`, or a fact `defined in` a place whose law is not encoded and that it stands in for.
    const todo = { shown: false, blocks: new Set(blocks.filter(b => b.todo)) };
    let dim = 1, dpr = 1, vw = 1, vh = 1, fitK = 0.01, ready = false, raf = 0, anim = null, tick = 0, moved = 0;
    let inks = 0;                               // bumped when the colours or fonts change: drawn text is stale
    const cam = { x: 0, y: 0, k: 0.01 };
    const plane = { blocks, passages, parts, files: C.files, tokens };

    // ---- pictures of the pages, for while they are small

    const atlases = new Map();
    function atlas(level, i, ask) {
      const key = level.w + '_' + i;
      let t = atlases.get(key);
      if (!t && ask) {
        t = { img: new Image(), ok: false, used: tick };
        t.img.decoding = 'async';
        t.img.onload = () => { t.ok = true; draw(); };
        t.img.src = `a${key}.webp`;
        atlases.set(key, t);
        if (atlases.size > 18) {                // let go of the one looked at longest ago
          let oldest = null;
          for (const [k, v] of atlases) if (!v.pinned && (!oldest || v.used < atlases.get(oldest).used)) oldest = k;
          if (oldest !== null && atlases.get(oldest).used < tick) { atlases.get(oldest).img.src = ''; atlases.delete(oldest); }
        }
      }
      if (t) t.used = tick;
      return t;
    }

    function drawPicture(s, top, x, y, w, h) {
      for (let l = top; l >= 0; l--) {                    // the level wanted, or until it comes a smaller one
        const level = C.levels[l], t = atlas(level, Math.floor(s / level.per), l === top);
        if (!t || !t.ok) continue;
        const cell = s % level.per;
        ctx.drawImage(t.img, cell % level.cols * level.w, Math.floor(cell / level.cols) * level.h, level.w, level.h, x, y, w, h);
        return;
      }
      ctx.fillStyle = '#fff'; ctx.fillRect(x, y, w, h);
    }

    // ---- the pages themselves, drawn from the official PDF once they are large

    const pdfjs = window.pdfjsLib || null;
    if (pdfjs) pdfjs.GlobalWorkerOptions.workerSrc = PDFJS + 'pdf.worker.min.js';
    const docs = new Map(), read = new Map(), failed = new Set();
    let wanted = [], busy = false, settle = 0;
    let rough = false;                          // the last frame was drawn quickly, while the view moved

    function chunk(i) {
      let d = docs.get(i);
      if (!d) {
        d = { used: tick, doc: fetch(`c${String(i).padStart(3, '0')}.pdf`)
          .then(r => { if (!r.ok) throw new Error('no chunk ' + i); return r.arrayBuffer(); })
          .then(data => pdfjs.getDocument({ data }).promise) };
        docs.set(i, d);
        if (docs.size > 8) {
          let oldest = null;
          for (const [k, v] of docs) if (k !== i && (oldest === null || v.used < docs.get(oldest).used)) oldest = k;
          docs.get(oldest).doc.then(doc => doc.destroy()).catch(() => {});
          docs.delete(oldest);
        }
      }
      d.used = tick;
      return d.doc;
    }

    async function pump() {
      if (busy || !pdfjs || anim || performance.now() - moved < 110) return;
      const job = wanted.find(j => !failed.has(j.slot) && (!read.has(j.slot) || read.get(j.slot).w < j.w));
      if (!job) return;
      busy = true;
      try {
        const doc = await chunk(Math.floor(job.slot / C.chunk));
        const page = await doc.getPage(job.slot % C.chunk + 1);
        const viewport = page.getViewport({ scale: job.w / C.points[0] });
        const sheet = document.createElement('canvas');
        sheet.width = Math.round(viewport.width); sheet.height = Math.round(viewport.height);
        await page.render({ canvasContext: sheet.getContext('2d', { alpha: false }), viewport }).promise;
        page.cleanup();
        read.set(job.slot, { canvas: sheet, w: job.w, used: tick });
        let held = 0;                                     // keep what was looked at last, to a limit
        for (const v of read.values()) held += v.canvas.width * v.canvas.height;
        const keep = new Set(wanted.map(j => j.slot));
        while (held > 44e6) {
          let oldest = null;
          for (const [k, v] of read) if (!keep.has(k) && (oldest === null || v.used < read.get(oldest).used)) oldest = k;
          if (oldest === null) break;
          held -= read.get(oldest).canvas.width * read.get(oldest).canvas.height;
          read.get(oldest).canvas.width = 0; read.delete(oldest);
        }
        draw();
      } catch (e) {
        failed.add(job.slot);
        if (window.console) console.warn('page ' + (job.slot + 1) + ' could not be drawn from the PDF', e);
      }
      busy = false;
      pump();
    }

    // ---- the words of the pages, as pdf.js reads them, to find where a hit is printed

    const texts = new Map();                    // slot -> a promise of { str, runs }
    const ruler = document.createElement('canvas').getContext('2d');
    ruler.font = `100px ${PRINT}`;
    function pageText(slot) {
      if (!pdfjs) return Promise.resolve(null);
      let t = texts.get(slot);
      if (!t) {
        t = chunk(Math.floor(slot / C.chunk)).then(doc => doc.getPage(slot % C.chunk + 1))
          .then(page => page.getTextContent()).then(laidOut);
        t.catch(() => texts.delete(slot));
        texts.set(slot, t);
        if (texts.size > 64) texts.delete(texts.keys().next().value);
      }
      return t;
    }
    /** A page's words as one string, as find.js has them: the running head left out, its lines joined
        by a space, and a word broken over two lines made whole. Each run of it knows where it is printed:
        { at, n, str, x, y, w, size, whole }, whole being its width in the face measured with. */
    function laidOut(content) {
      let str = '', eol = false;
      const runs = [];
      for (const it of content.items) {
        const yTop = C.points[1] - it.transform[5];
        if (typeof it.str !== 'string' || yTop < C.head || (C.foot && yTop > C.foot)) continue;
        if (it.str) {
          if (eol && /\p{L}- $/u.test(str) && /^\p{Ll}/u.test(it.str)) {
            str = str.slice(0, -2);
            const last = runs[runs.length - 1];
            if (last) last.n = Math.min(last.n, str.length - last.at);
          }
          eol = false;
          const [, , c, d, x, y] = it.transform;
          runs.push({ at: str.length, n: it.str.length, str: it.str, x, y, w: it.width, size: Math.hypot(c, d) || it.height || 8,
                      whole: ruler.measureText(it.str).width });
          str += it.str;
        }
        if (it.hasEOL) { if (!str.endsWith(' ')) str += ' '; eol = true; }
      }
      return { str, runs };
    }
    /** How far into a run of print its i-th letter starts, as a share of the run. */
    function share(r, i) {
      if (i <= 0) return 0;
      if (i >= r.str.length) return 1;
      return r.whole ? ruler.measureText(r.str.slice(0, i)).width / r.whole : i / r.str.length;
    }
    /** The rectangles, in the page's units, of the letters a..z of a page's words: one to a line. */
    function rectsOf(t, a, z) {
      const out = [], u = PW / C.points[0];
      for (const r of t.runs) {
        const lo = Math.max(a, r.at), hi = Math.min(z, r.at + r.n);
        if (lo >= hi) continue;
        const x0 = r.x + r.w * share(r, lo - r.at), x1 = r.x + r.w * share(r, hi - r.at);
        const y = (C.points[1] - r.y - r.size * 0.8) * u, h = r.size * 1.08 * u, last = out[out.length - 1];
        if (last && Math.abs(last[1] - y) < 3 && x0 * u >= last[0] - 2) { last[2] = (x1 + 1.2) * u - last[0]; continue; }
        out.push([(x0 - 1.2) * u, y, (x1 - x0 + 2.4) * u, h]);
      }
      return out;
    }
    /** Where the hits on a page are printed: a promise of a list, a hit to an entry, of its rectangles. */
    function hitsOn(slot) {
      const known = found.hits.get(slot);
      if (known) return Array.isArray(known) ? Promise.resolve(known) : known;
      const map = found.hits, re = found.re;       // a new search makes a new map: this one's answer is then dropped
      found.busy++;
      const done = out => {
        if (map === found.hits) { found.busy--; map.set(slot, out); draw(); }
        return out;
      };
      const asked = pageText(slot).then(t => t ? [...t.str.matchAll(re)].map(m => rectsOf(t, m.index, m.index + m[0].length)).filter(r => r.length) : [])
        .then(done, () => done([]));
      map.set(slot, asked);
      return asked;
    }
    /** The stretches of a line set on a sheet that the search finds. */
    function foundIn(line) {
      let out = found.lines.get(line);
      if (!out) found.lines.set(line, out = [...line.t.matchAll(found.re)].filter(m => m.index >= line.pad).map(m => [m.index, m.index + m[0].length]));
      return out;
    }

    // ---- the sheets of Bracton

    /** Where a place in a block's text is written on its sheet: across and down, in the sheet's units. */
    function placeOf(item, n, at) {
      let i = item.lines.findIndex(l => l.n === n && at >= l.from && at < l.from + l.t.length - l.pad);
      if (i < 0) i = Math.max(0, item.lines.findIndex(l => l.n === n));
      const line = item.lines[i];
      return { x: CODE_L + (Math.max(at, line.from) - line.from + line.pad) * CW, y: item.y + ((item.again ? 1 : 0) + i + 0.5) * CODE_LH };
    }
    /** The sheet and the block on it where a cite is written: the one pointed at, or the one beside the words. */
    function writtenAt(link) {
      if (lit.lead && lit.lead.lead.link === link) return lit.lead;
      if (!link.passage) return null;
      for (const sheet of sheets.get(link.passage.slot) || [])
        for (const item of sheet.blocks) if (item.block.links.includes(link)) return { sheet, item };
      return null;
    }
    const leadOf = (item, link) => item.block.leads[link.line].find(l => l.link === link) || { from: 0 };
    /** The ends of a cite's thread on the plane: the words on the page, and the line on the sheet. */
    function ends(link) {
      const at = link.passage && writtenAt(link);
      if (!at) return null;
      const r = (link.phrase || link.passage.wash)[0], spot = placeOf(at.item, link.line, leadOf(at.item, link).from);
      return { words: { x: xs[r[0]] + r[1] + r[3] + 3, y: ys[r[0]] + r[2] + r[4] / 2 },
               line: { x: at.sheet.x + spot.x - 6, y: at.sheet.y + spot.y - CODE_LH * 0.12 } };
    }

    // ---- the view

    function readColors() {
      const style = getComputedStyle(canvas);
      for (const name of ['desk', 'ink', 'ink-soft', 'halo', 'page-ink', 'mark', 'wash', 'wash-strong', 'pen',
                          'sheet', 'sheet-ink', 'sheet-soft', 'sheet-kw', 'sheet-head', 'sheet-lit', 'sheet-stub', 'todo', 'todo-strong', 'find', 'find-now',
                          'trail', 'trail-out', 'trail-goal', 'trail-way', 'trail-ask', 'trail-ask-optional', 'trail-said', 'trail-said-ink'])
        colors[name] = style.getPropertyValue('--' + name).trim() || '#888';
      dim = parseFloat(style.getPropertyValue('--page-dim')) || 1;
      inks++;                                      // what was drawn in the old colours is redrawn
    }

    plane.pad = () => vw < 560 ? { l: 10, r: 10, t: 14, b: 14 } : { l: 24, r: 24, t: 22, b: 22 };

    function fitView() {
      const pad = plane.pad();
      return { k: fitK, x: bounds.x - (pad.l + (vw - pad.l - pad.r - bounds.w * fitK) / 2) / fitK,
               y: bounds.y - (pad.t + (vh - pad.t - pad.b - bounds.h * fitK) / 2) / fitK };
    }

    function resize() {
      const box = canvas.getBoundingClientRect();
      const atFit = vw <= 1 || Math.abs(cam.k - fitK) < 1e-9;
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      vw = Math.max(1, box.width); vh = Math.max(1, box.height);
      canvas.width = Math.round(vw * dpr); canvas.height = Math.round(vh * dpr);
      const pad = plane.pad();
      fitK = Math.min((vw - pad.l - pad.r) / bounds.w, (vh - pad.t - pad.b) / bounds.h);
      if (atFit) Object.assign(cam, fitView());
      draw();
    }

    const maxK = () => 2.4, minK = () => fitK * 0.6;

    function clampView() {
      cam.k = Math.min(maxK(), Math.max(minK(), cam.k));
      const mx = vw * 0.5 / cam.k, my = vh * 0.5 / cam.k;
      cam.x = Math.min(bounds.x + bounds.w - mx, Math.max(bounds.x - mx, cam.x));
      cam.y = Math.min(bounds.y + bounds.h - my, Math.max(bounds.y - my, cam.y));
      moved = performance.now();
    }

    function zoomAt(mx, my, factor) {
      anim = null;
      const wx = cam.x + mx / cam.k, wy = cam.y + my / cam.k;
      cam.k = Math.min(maxK(), Math.max(minK(), cam.k * factor));
      cam.x = wx - mx / cam.k; cam.y = wy - my / cam.k;
      clampView(); draw();
    }

    /** A smooth path between two views, each [centre x, centre y, width shown] (van Wijk and Nuij). */
    function zoomPath(p0, p1) {
      const rho = Math.SQRT2, rho2 = 2, rho4 = 4;
      const [ux0, uy0, w0] = p0, [ux1, uy1, w1] = p1, dx = ux1 - ux0, dy = uy1 - uy0, d2 = dx * dx + dy * dy;
      let at, S;
      if (d2 < 1e-9) {
        S = Math.log(w1 / w0) / rho;
        at = t => [ux0 + t * dx, uy0 + t * dy, w0 * Math.exp(rho * t * S)];
      } else {
        const d1 = Math.sqrt(d2), b0 = (w1 * w1 - w0 * w0 + rho4 * d2) / (2 * w0 * rho2 * d1),
              b1 = (w1 * w1 - w0 * w0 - rho4 * d2) / (2 * w1 * rho2 * d1),
              r0 = Math.log(Math.sqrt(b0 * b0 + 1) - b0), r1 = Math.log(Math.sqrt(b1 * b1 + 1) - b1);
        S = (r1 - r0) / rho;
        at = t => {
          const s = t * S, c = Math.cosh(r0), u = w0 / (rho2 * d1) * (c * Math.tanh(rho * s + r0) - Math.sinh(r0));
          return [ux0 + u * dx, uy0 + u * dy, w0 * c / Math.cosh(rho * s + r0)];
        };
      }
      return { at, ms: Math.min(1700, Math.max(380, Math.abs(S) * 520)) };
    }

    function goTo(view) {
      if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) { Object.assign(cam, view); clampView(); draw(); return; }
      const from = [cam.x + vw / 2 / cam.k, cam.y + vh / 2 / cam.k, vw / cam.k];
      const to = [view.x + vw / 2 / view.k, view.y + vh / 2 / view.k, vw / view.k];
      anim = { path: zoomPath(from, to), start: performance.now() };
      draw();
    }

    /** Bring a rectangle of the plane into view, in the part of the canvas that is free. */
    plane.flyTo = (rect, fill) => {
      const pad = plane.pad();
      const k = Math.min(maxK(), Math.max(minK(),
        Math.min((vw - pad.l - pad.r) / rect.w, (vh - pad.t - pad.b) / rect.h) * (fill || 0.9)));
      goTo({ k, x: rect.x + rect.w / 2 - (pad.l + (vw - pad.l - pad.r) / 2) / k,
             y: rect.y + rect.h / 2 - (pad.t + (vh - pad.t - pad.b) / 2) / k });
    };
    plane.fit = () => goTo(fitView());
    /** The whole title, at once: where a first visit starts, to be flown in from. */
    plane.fitNow = () => { anim = null; Object.assign(cam, fitView()); clampView(); draw(); };
    /** Where the view is, as its middle and its scale, and back to it: what the history keeps. */
    plane.view = () => ({ x: cam.x + vw / 2 / cam.k, y: cam.y + vh / 2 / cam.k, k: cam.k });
    plane.setView = (v, now) => {
      const view = { k: v.k, x: v.x - vw / 2 / v.k, y: v.y - vh / 2 / v.k };
      if (now) { anim = null; Object.assign(cam, view); clampView(); draw(); } else goTo(view);
    };
    /** A form, its top filling the view; or, with `whole`, all of it, in the middle of the view. */
    plane.toForm = (id, whole) => {
      const f = forms.find(f => f.id === id);
      if (!f) return;
      if (whole) {
        const m = f.w * 0.03;
        return plane.flyTo({ x: f.x - m, y: f.y - m, w: f.w + 2 * m, h: f.h + 2 * m }, 1);
      }
      plane.flyTo({ x: f.x - 20, y: f.y - 20, w: f.w + 40, h: Math.min(f.h, f.w * 0.75) }, 0.98);   // its top, to read
    };
    /** A form has grown or shrunk to hold what it says: its height on the plane, which is its height in CSS pixels. */
    plane.formHeight = (id, h) => {
      const f = forms.find(f => f.id === id);
      if (!f || !(h > 0)) return;
      h *= f.scale || 1;                        // a sheet drawn larger than it is laid out
      if (Math.abs(f.h - h) < 1) return;
      f.h = h;
      restack();
      reach();
      draw();
    };
    // Sheets the page lays on the plane as it goes, as a ledger is, in a column of their own to the
    // right of the forms, each level with the page of the block it is about, and none over another
    const LEDGERS = W + RIGHT + FORM_GAP;
    /** The plane reaches as far as the pages and every sheet on it. */
    function reach() {
      bounds.w = Math.max(W, ...forms.map(f => f.x + f.w)) - bounds.x;
      bounds.h = Math.max(H, ...forms.map(f => f.y + f.h)) - bounds.y;
    }
    /** Each sheet in the column under the one above it, where it would lie over it; the column beyond
        a sheet laid beside the pages, while there is one. */
    function restack() {
      const beside = forms.find(f => f.beside);
      const x = beside ? Math.max(LEDGERS, beside.x + beside.w + FORM_GAP) : LEDGERS;
      const column = forms.filter(f => f.added && !f.beside).sort((a, b) => a.y - b.y);
      for (const f of column) f.x = x;
      for (let i = 1; i < column.length; i++)
        column[i].y = Math.max(column[i].y, column[i - 1].y + column[i - 1].h + GY);
    }
    /** Lay a sheet on the plane: w wide, beside the column of sheets, level with the page beside
        which a line of a file is set (or with the top). With `beside`, it lies instead at the top,
        right beside the pages, drawn `scale` times as large as it is laid out (its layout w / scale
        wide), and the column of sheets goes beyond it. Where it lies, { x, y, w, h }. */
    plane.addSheet = (id, w, at, opts) => {
      const b = at && blockAt(at.path, at.line), slot = b ? b.b.home : null;
      const f = opts && opts.beside
        ? { id, added: true, beside: true, scale: opts.scale || 1, x: W + FORM_GAP, y: 0, w, h: w }
        : { id, added: true, x: LEDGERS, y: slot !== null && slot !== undefined && ys[slot] !== undefined ? ys[slot] : 0, w, h: PH };
      forms.push(f);
      restack(); reach(); draw();
      return f;
    };
    plane.removeSheet = id => {
      const i = forms.findIndex(f => f.id === id && f.added);
      if (i >= 0) { forms.splice(i, 1); restack(); reach(); draw(); }
    };
    /** What the page does over the canvas, as the canvas would do it: zoom at a point, and pan. */
    plane.wheel = (mx, my, deltaY, deltaMode, ctrl) =>
      zoomAt(mx, my, Math.exp(-deltaY * (deltaMode === 1 ? 32 : 1) * (ctrl ? 0.012 : 0.0022)));
    plane.panBy = (dx, dy) => { anim = null; cam.x -= dx / cam.k; cam.y -= dy / cam.k; clampView(); draw(); };
    function zoomed(f) {
      const k = Math.min(maxK(), Math.max(minK(), cam.k * f));
      const cx = cam.x + vw / 2 / cam.k, cy = cam.y + vh / 2 / cam.k;
      return { k, x: cx - vw / 2 / k, y: cy - vh / 2 / k };
    }
    plane.zoomBy = f => goTo(zoomed(f));
    /** A page, with the sheet beside it, around a height on it. */
    function flyToPage(slot, y) {
      const pad = plane.pad(), w = Math.min(spread(slot), PW + GX + SHEET) + 60;     // the page and its first sheet
      const h = Math.min(PH + 40, w * (vh - pad.t - pad.b) / Math.max(200, vw - pad.l - pad.r));
      plane.flyTo({ x: xs[slot] - 30, y: ys[slot] + Math.max(-20, Math.min(PH + 20 - h, y - h / 2)), w, h }, 1);
    }
    plane.toPage = page => flyToPage(Math.max(0, Math.min(N - 1, page - 1)), PH * 0.3);
    /** Bring a point of the plane to the middle, close enough to read. */
    function flyToPoint(x, y) {
      const pad = plane.pad(), wide = vw - pad.l - pad.r;
      const k = Math.max(cam.k, Math.min(maxK(), wide / (PW * 2.3)));
      goTo({ k, x: x - (pad.l + wide / 2) / k, y: y - (pad.t + (vh - pad.t - pad.b) / 2) / k });
    }

    // ---- drawing

    function draw() { if (!raf) raf = requestAnimationFrame(frame); }

    function frame(now) {
      raf = 0;
      if (!ready) return;
      if (anim) {
        const t = Math.min(1, (now - anim.start) / anim.path.ms);
        const e = t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
        const [cx, cy, w] = anim.path.at(e);
        cam.k = vw / w; cam.x = cx - w / 2; cam.y = cy - vh / 2 / cam.k;
        moved = now;
        if (t >= 1) anim = null; else draw();
      }
      tick++;
      render();
      clearTimeout(settle);
      settle = setTimeout(() => { if (rough) draw(); pump(); }, 130);   // once still, drawn again finely
    }

    const sx = x => (x - cam.x) * cam.k, sy = y => (y - cam.y) * cam.k;

    function render() {
      const k = cam.k, w = PW * k, need = w * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.globalCompositeOperation = 'source-over';
      ctx.fillStyle = colors.desk;
      ctx.fillRect(0, 0, vw, vh);
      title(k);
      headings(k);

      // the pages: from the PDF where they have been drawn, else the nearest picture
      let top = C.levels.findIndex(l => l.w >= need * 0.75);
      if (top < 0) top = C.levels.length - 1;
      const reading = pdfjs && need >= 380, width = READ.find(r => r >= need * 0.85) || READ[READ.length - 1];
      const wy0 = cam.y, wy1 = cam.y + vh / k, wx0 = cam.x, wx1 = cam.x + vw / k, cx = cam.x + vw / 2 / k, cy = cam.y + vh / 2 / k;
      const snap = w < 40 ? v => Math.round(v * dpr) / dpr : v => v;
      const marks = [], shown = [], seen = [];
      wanted = [];
      // the best smoothing costs the most: while the view moves, the cheapest, and the best once it stops
      rough = !!anim || performance.now() - moved < 120;
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = rough ? 'low' : need < 256 ? 'high' : 'medium';
      ctx.globalAlpha = dim;
      for (const row of rows) {
        if (row.y + PH < wy0 || row.y > wy1) continue;
        const y = snap(sy(row.y)), h = Math.max(1 / dpr, snap(sy(row.y + PH)) - y);
        for (let s = row.from; s <= row.to; s++) {
          if (xs[s] + spread(s) < wx0 || xs[s] > wx1) continue;
          if (onPage.has(s)) marks.push(s);
          if (sheets.has(s)) shown.push(...sheets.get(s));
          if (xs[s] + PW < wx0) continue;
          seen.push(s);
          const x = snap(sx(xs[s])), pw = Math.max(1 / dpr, snap(sx(xs[s] + PW)) - x);
          const drawn = reading && read.get(s);
          if (drawn) { drawn.used = tick; ctx.drawImage(drawn.canvas, x, y, pw, h); }
          else drawPicture(s, top, x, y, pw, h);
          if (reading) wanted.push({ slot: s, w: width, d: Math.hypot(xs[s] + PW / 2 - cx, row.y + PH / 2 - cy) });
        }
      }
      ctx.globalAlpha = 1;
      wanted.sort((a, b) => a.d - b.d);

      // the words that are quoted, in highlighter, once they can be made out
      // Each blended rectangle costs the GPU a copy of what is under it, so all of a colour is one path.
      ctx.globalCompositeOperation = 'multiply';
      const washed = new Path2D(), marked = new Path2D();
      for (const s of w < 46 ? [] : marks) {
        const x = sx(xs[s]), y = sy(ys[s]);
        for (const { r, link } of onPage.get(s).phrase)
          (lit.links.has(link) ? marked : washed).rect(x + r[1] * k, y + r[2] * k, r[3] * k, r[4] * k);
      }
      ctx.fillStyle = colors.wash; ctx.fill(washed);
      ctx.fillStyle = colors.mark; ctx.fill(marked);
      // a cite that quotes no words lights the paragraph it names, while it is pointed at
      const strong = new Path2D();
      for (const link of lit.links) if (!link.phrase && link.passage)
        for (const r of link.passage.wash) strong.rect(sx(xs[r[0]] + r[1]), sy(ys[r[0]] + r[2]), r[3] * k, r[4] * k);
      ctx.fillStyle = colors['wash-strong']; ctx.fill(strong);
      if (found.on.size) searched(seen, k, w, cx, cy, reading);
      ctx.globalCompositeOperation = 'source-over';

      trail.hits = [];
      for (const sheet of shown) drawSheet(sheet, k, w);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      for (const f of forms) {                   // a form's place, for while it is too small to show itself
        if (f.x > wx1 || f.x + f.w < wx0 || f.y > wy1 || f.y + f.h < wy0) continue;
        ctx.globalAlpha = dim; ctx.fillStyle = colors.sheet;
        ctx.fillRect(sx(f.x), sy(f.y), f.w * k, f.h * k);
        ctx.globalAlpha = 1;
      }
      if (w >= 60) threads();
      if (trail.edges.length || trail.kinds.size) trailThreads(k);
      labels(k, w);
      if (plane.onframe) plane.onframe(cam, forms);
    }

    /** What the search finds on the pages in view: a page with hits tinted while it is small, or until
        where they are printed is known, and then the hits, the one gone to the strongest and ringed. */
    function searched(seen, k, w, cx, cy, reading) {
      const want = [], others = new Path2D(), current = new Path2D();
      let ring = null;
      for (const s of seen) {
        if (!found.on.has(s)) continue;
        const x = sx(xs[s]), y = sy(ys[s]), hits = found.hits.get(s), placed = Array.isArray(hits) && hits.length;
        if (w < 120 || !placed) {
          ctx.globalAlpha = w < 120 ? 0.8 : 0.22;
          ctx.fillStyle = colors.find; ctx.fillRect(x, y, w, PH * k);
          ctx.globalAlpha = 1;
        }
        if (reading && !hits) want.push(s);       // placed once the page is read from the PDF anyway
        if (w < 46 || !placed) continue;
        const now = found.current && found.current.slot === s ? Math.min(found.current.n, hits.length - 1) : -1;
        hits.forEach((rects, n) => {
          for (const r of rects) (n === now ? current : others).rect(x + r[0] * k, y + r[1] * k, r[2] * k, r[3] * k);
        });
        if (now >= 0) ring = hits[now].map(r => [x + r[0] * k, y + r[1] * k, r[2] * k, r[3] * k]);
      }
      ctx.fillStyle = colors.find; ctx.fill(others);
      ctx.fillStyle = colors['find-now']; ctx.fill(current);
      // the nearest pages first, a few at a time and not on the move, so as not to keep the pages waiting
      if (anim) want.length = 0;
      want.sort((a, b) => Math.hypot(xs[a] - cx, ys[a] - cy) - Math.hypot(xs[b] - cx, ys[b] - cy));
      for (const s of want.slice(0, Math.max(0, 3 - found.busy))) hitsOn(s);
      if (ring) {
        ctx.globalCompositeOperation = 'source-over';
        ctx.strokeStyle = colors['find-now']; ctx.lineWidth = 2;
        for (const r of ring) ctx.strokeRect(r[0] - 3, r[1] - 3, r[2] + 6, r[3] + 6);
      }
    }

    /** The title, written on the table above the pages, so it grows and goes with them. */
    function title(k) {
      const size = TITLE * k, y = sy(-TITLE * 1.25), x = sx(0);
      if (y + size < 0 || y - size * 2 > vh || size > 600) return;
      ctx.textBaseline = 'alphabetic'; ctx.textAlign = 'left';
      ctx.fillStyle = colors.ink;
      ctx.font = `600 ${size}px ${SERIF}`;
      ctx.fillText(C.title, x, y);
      const lead = ctx.measureText(C.title + ' ').width;
      ctx.font = `400 ${size}px ${SERIF}`;
      ctx.fillText(C.name, x + lead, y);
      ctx.fillStyle = colors['ink-soft'];
      ctx.font = `500 ${size * 0.36}px ${SANS}`;
      if ('letterSpacing' in ctx) ctx.letterSpacing = (size * 0.36 * 0.08) + 'px';
      ctx.fillText(C.edition.toUpperCase(), x, y + size * 0.62);
      if ('letterSpacing' in ctx) ctx.letterSpacing = '0px';
    }

    /** The names of the subtitles, in the margin, growing and going with the pages. */
    function headings(k) {
      const size = HEAD * k;
      if (size < 4) return;
      ctx.textBaseline = 'alphabetic'; ctx.textAlign = 'right';
      ctx.fillStyle = colors.ink;
      ctx.font = `600 ${size}px ${SERIF}`;
      const x = sx(-HEAD_GAP);
      if (x < 0) return;
      for (const h of heads) {
        const y = sy(h.g.y0) + size * 0.8;
        if (y - size > vh || y + (h.lines.length - 1) * HEAD_LH * k < 0) continue;
        h.lines.forEach((line, i) => ctx.fillText(line, x, y + i * HEAD_LH * k));
      }
    }

    const INK = { kw: 'sheet-kw', label: 'sheet-ink', head: 'sheet-head', stub: 'sheet-stub', str: 'sheet-soft', com: 'sheet-soft', '': 'sheet-ink' };

    /** The words of a block as they are set on a sheet, in g, which is in the sheet's units. */
    function paintText(g, s, FS, LH, cw, face) {
      let y = s.y + LH * 0.78;
      if (s.again) {
        g.font = `italic 400 ${FS * 0.8}px ${SERIF}`; g.fillStyle = colors['sheet-soft'];
        g.fillText('shown again from the sheet beside page ' + (s.block.home + 1), CODE_L, y);
        y += LH;
      }
      for (const line of s.lines) {
        // a line is coloured as it is written in the file, however many lines it is set on
        const ink = s.block.ink[line.n] || (s.block.ink[line.n] = inked(s.block, line.n));
        for (let c = line.pad, end; c < line.t.length; c = end) {
          const k = ink[line.from + c - line.pad];
          for (end = c + 1; end < line.t.length && ink[line.from + end - line.pad] === k; end++);
          const run = line.t.slice(c, end);
          if (!run.trim()) continue;
          g.font = face[k] || face[''];
          g.fillStyle = colors[INK[k]];
          g.fillText(run, CODE_L + c * cw, y);
          if (k === 'stub') {                        // a stub is underlined, as a mistake is in an editor
            g.strokeStyle = colors['sheet-stub']; g.lineWidth = Math.max(1, FS * 0.08);
            g.setLineDash([FS * 0.25, FS * 0.15]);
            g.beginPath(); g.moveTo(CODE_L + c * cw, y + FS * 0.22); g.lineTo(CODE_L + end * cw, y + FS * 0.22); g.stroke();
            g.setLineDash([]);
          }
        }
        y += LH;
      }
    }

    // The words on the sheets, drawn once at a step of scale and kept, so that a frame sets down a
    // picture of each block rather than every run of its text again. Close up, where few blocks are
    // in view, they are drawn as text, to be sharp. What is kept is let go of, the least lately seen
    // first, past a budget of pixels.
    const TEXT_BUDGET = 40e6, TEXT_CLOSE = 10;     // pixels kept; from this size of type up, drawn as text
    const pictured = new Set();
    let pixels = 0;
    function letGo(o) {
      pixels -= o.picture.canvas.width * o.picture.canvas.height;
      o.picture.canvas.width = 0; o.picture = null; pictured.delete(o);
    }
    function textPicture(s, FS, LH, cw, face, scale) {
      const step = Math.pow(2, Math.ceil(Math.log2(scale) * 2) / 2);    // half an octave at a time, from above
      const top = s.y - LH, bottom = s.y + ((s.again ? 1 : 0) + s.lines.length + 1) * LH;
      let p = s.picture;
      if (!p || p.step !== step || p.inks !== inks) {
        if (p) letGo(s);
        const wide = Math.max(1, Math.ceil((SHEET - CODE_R + 20) * step)), high = Math.max(1, Math.ceil((bottom - top) * step));
        // room is made from what this frame has not drawn, the least lately seen first; if what is in
        // view is more than the budget holds, it is drawn as text, rather than pictured anew each frame
        while (pixels + wide * high > TEXT_BUDGET) {
          let oldest = null;
          for (const o of pictured) if (o.picture.used < tick && (!oldest || o.picture.used < oldest.picture.used)) oldest = o;
          if (!oldest) return null;
          letGo(oldest);
        }
        const canvas = document.createElement('canvas');
        canvas.width = wide; canvas.height = high;
        const g = canvas.getContext('2d');
        g.setTransform(step, 0, 0, step, 0, -top * step);
        g.textBaseline = 'alphabetic'; g.textAlign = 'left';
        paintText(g, s, FS, LH, cw, face);
        p = s.picture = { canvas, step, inks, top, bottom, lines: s.lines };
        pixels += wide * high;
        pictured.add(s);
      }
      p.used = tick;
      return p;
    }

    function drawSheet(sheet, k, w) {
      const f = sheet.f, FS = CODE_FS * f, LH = CODE_LH * f;
      const snap = w < 40 ? v => Math.round(v * dpr) / dpr : v => v;
      const x0 = snap(sx(sheet.x)), y0 = snap(sy(sheet.y)), fpx = FS * k;
      const hit = sheet.blocks.some(s => found.blocks.has(s.block));
      const left = todo.shown && sheet.blocks.some(s => todo.blocks.has(s.block));
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      // the same quiet blue however small it is, but where the search finds something, or something is left to do
      ctx.fillStyle = hit && w < 14 ? colors.find : left && w < 14 ? colors['todo-strong'] : colors.sheet;
      ctx.fillRect(x0, y0, Math.max(1 / dpr, snap(sx(sheet.x + SHEET)) - x0), Math.max(1 / dpr, snap(sy(sheet.y + PH)) - y0));
      if (w < 14) return;
      ctx.fillStyle = colors.pen; ctx.fillRect(x0, y0, 4 * k, PH * k);
      ctx.setTransform(k * dpr, 0, 0, k * dpr, x0 * dpr, y0 * dpr);
      ctx.textBaseline = 'alphabetic'; ctx.textAlign = 'left';
      const cw = CW * f;
      const face = { kw: `600 ${FS}px ${MONO}`, label: `600 ${FS}px ${MONO}`, head: `600 ${FS}px ${MONO}`, stub: `600 ${FS}px ${MONO}`, com: `italic 400 ${FS}px ${MONO}`, '': `400 ${FS}px ${MONO}` };
      if (fpx >= 4.5) {
        ctx.font = `400 9.5px ${MONO}`; ctx.fillStyle = colors['sheet-soft'];
        if (sheet.blocks.length) ctx.fillText(sheet.blocks[0].block.file.path, CODE_L, 62);
        ctx.textAlign = 'right'; ctx.fillText('beside page ' + (sheet.slot + 1) + (sheet.k ? ', sheet ' + (sheet.k + 1) : ''), SHEET - CODE_R, 62);
        ctx.textAlign = 'left';
      }
      const kept = fpx >= 3.4 && fpx < TEXT_CLOSE;              // the words, as a picture kept from frame to frame
      for (const s of sheet.blocks) {
        let y = s.y + LH * 0.78;
        ctx.fillStyle = colors['sheet-lit'];
        if (lit.flash && lit.flash.block === s.block && !s.again) ctx.fillRect(CODE_L - 12, s.y - 5, SHEET - CODE_L - CODE_R + 24, s.h + 10);
        if (trail.selected === s.block && !s.again) {   // the block selected, ringed: its threads are drawn
          ctx.strokeStyle = colors.trail; ctx.lineWidth = 2.2;
          ctx.strokeRect(CODE_L - 13, s.y - 6, SHEET - CODE_L - CODE_R + 26, s.h + 12);
        }
        const undone = todo.shown && todo.blocks.has(s.block) && !s.again;
        if (undone) {                                    // left to do: washed in red, under anything else
          ctx.fillStyle = colors.todo;
          ctx.fillRect(CODE_L - 12, s.y - 5, SHEET - CODE_L - CODE_R + 24, s.h + 10);
        }
        const on = trail.kinds.get(s.block);
        if (on && !s.again) {                            // on the way from the goal: the goal, a rule on the way, or what is asked
          ctx.fillStyle = colors[on === 'goal' ? 'trail-goal' : on === 'ask' ? (trail.optional.has(s.block) ? 'trail-ask-optional' : 'trail-ask') : on === 'said' ? 'trail-said' : 'trail-way'];
          ctx.globalAlpha = trail.current && trail.current.blocks.has(s.block) || on !== 'way' ? 1 : 0.55;
          ctx.fillRect(CODE_L - 12, s.y - 5, SHEET - CODE_L - CODE_R + 24, s.h + 10);
          ctx.globalAlpha = 1; ctx.fillStyle = colors['sheet-lit'];
        }
        if (undone) {                                    // and ruled down its left, which a tint on the way leaves showing
          ctx.fillStyle = colors['sheet-stub'];
          ctx.fillRect(CODE_L - 12, s.y - 5, 3.5, s.h + 10);
          ctx.fillStyle = colors['sheet-lit'];
        }
        const faint = s.again && !s.block.links.some(l => lit.links.has(l)) ? 0.6 : 1;
        if (s.again) y += LH;
        // what is lit, and what the search finds, under the words
        for (const line of s.lines) {
          for (const lead of s.block.leads[line.n]) {       // what is pointed at, and a cite whose words are
            const pointed = lit.lead && lit.lead.item === s && (lit.lead.lead === lead ||
              (lead.variable && lead.variable === lit.lead.lead.variable));      // a variable lights wherever its block writes it
            if (!pointed && !(lead.link && lit.links.has(lead.link))) continue;
            const a = Math.max(lead.from, line.from), z = Math.min(lead.to, line.from + line.t.length - line.pad);
            if (a >= z) continue;
            ctx.globalAlpha = 1; ctx.fillStyle = colors['sheet-lit'];
            ctx.fillRect(CODE_L + (a - line.from + line.pad) * cw - 2, y - LH * 0.78, (z - a) * cw + 4, LH);
          }
          const hits = found.blocks.has(s.block) ? foundIn(line) : NONE;
          if (fpx >= 3.4 && hits.length) {
            ctx.globalAlpha = 1; ctx.fillStyle = colors.find;
            for (const [a, z] of hits) ctx.fillRect(CODE_L + a * cw - 1, y - LH * 0.78, (z - a) * cw + 2, LH);
          }
          if (fpx < 3.4) {                                 // too small to read: a bar for each line
            const indent = line.t.length - line.t.trimStart().length;
            ctx.fillStyle = hits.length ? colors.find : undone ? colors['sheet-stub'] : line.first ? colors['sheet-kw'] : colors['sheet-ink'];
            ctx.globalAlpha = hits.length ? 1 : faint * (line.first ? 0.9 : undone ? 0.7 : 0.45);
            ctx.fillRect(CODE_L + indent * cw, y - FS * 0.62, (line.t.length - indent) * cw, FS * 0.5);
          }
          y += LH;
        }
        if (fpx >= 3.4) {
          ctx.globalAlpha = faint;
          const p = kept && textPicture(s, FS, LH, cw, face, k * dpr);
          if (p) ctx.drawImage(p.canvas, 0, p.top, p.canvas.width / p.step, p.bottom - p.top);
          else paintText(ctx, s, FS, LH, cw, face);
        }
        ctx.globalAlpha = 1;
      }
      // what the ledger chosen says of each fact declared here, over the declaration's description:
      // drawn after every block, so that one running past its block lies over the next
      if (fpx >= 3.4) for (const s of sheet.blocks) {
        const bnd = trail.bound.get(s.block);
        if (bnd) { boundLines(s, bnd.env, FS, LH, cw, face); heldMarks(s, bnd.held, LH, cw); }
        if (bnd && !trail.goalRows.get(s.block)) continue;
        if (s.again && !(s.block.decl && s.block.decl.n)) continue;
        const goals = trail.goalRows.get(s.block);
        const a = goals ? { pred: '', rows: goals.map(g => ({ id: g.key, args: g.args, value: g.value === null ? '?' : g.value, goal: true, keep: g.keep })), nos: [] } : trail.said.get(s.block);
        const q = trail.asking.get(s.block);
        if ((a || q) && !s.again) factRows(sheet, s, a, q, FS, LH, cw);
        else if (!a && !q) params(sheet, s, LH, cw, !!trail.sheet);
      }
    }
    /** A rule's lines, each with a variable it binds written as a pill of its value, as far as the
        sheet goes: what the rule has come to, there, for the goal. Words in quotes and comments are
        left as they are; a line with nothing bound in it is left as it is. */
    function boundLines(s, env, FS, LH, cw, face) {
      const on = trail.kinds.get(s.block);
      const tint = on ? colors[on === 'goal' ? 'trail-goal' : on === 'ask' ? 'trail-ask' : on === 'said' ? 'trail-said' : 'trail-way'] : colors.sheet;
      const alpha = on === 'way' && !(trail.current && trail.current.blocks.has(s.block)) ? 0.55 : 1;
      const right = SHEET - CODE_R + 8, PH_ = LH * 0.84, padX = cw * 0.5;
      s.lines.forEach((line, li) => {
        const ink = s.block.ink[line.n] || (s.block.ink[line.n] = inked(s.block, line.n));
        const k = c => ink[line.from + c - line.pad];
        const found = [];
        for (const m of line.t.matchAll(/[A-Za-z_][A-Za-z0-9_]*/g)) {
          if (m.index < line.pad || !/^[A-Z]/.test(m[0]) || !(m[0] in env)) continue;
          if (k(m.index) === 'str' || k(m.index) === 'com' || line.t[m.index + m[0].length] === '(') continue;
          found.push({ at: m.index, end: m.index + m[0].length, value: env[m[0]] });
        }
        if (!found.length) return;
        const top = s.y + LH * (li + (s.again ? 1 : 0)), base = top + LH * 0.78, mid = top + LH / 2;
        ctx.fillStyle = colors.sheet; ctx.fillRect(CODE_L - 4, top, right - CODE_L + 4, LH);
        ctx.globalAlpha = alpha; ctx.fillStyle = tint; ctx.fillRect(CODE_L - 4, top, right - CODE_L + 4, LH); ctx.globalAlpha = 1;
        let x = CODE_L + line.pad * cw, c = line.pad, cut = false;
        const text = (from, to) => {
          for (let i = from, end; i < to && !cut; i = end) {
            const kind = k(i);
            for (end = i + 1; end < to && k(end) === kind; end++);
            const run = line.t.slice(i, end);
            if (x + run.length * cw > right - cw) { cut = true; break; }
            ctx.font = face[kind] || face['']; ctx.fillStyle = colors[INK[kind]] || colors['sheet-ink'];
            ctx.fillText(run, x, base);
            x += run.length * cw;
          }
        };
        for (const f of found) {
          text(c, f.at);
          if (cut) break;
          const w = f.value.length * cw + 2 * padX;
          if (x + w > right - cw) { cut = true; break; }
          ctx.beginPath(); ctx.roundRect(x, mid - PH_ / 2, w, PH_, PH_ / 2);
          ctx.fillStyle = colors['sheet-lit']; ctx.fill(); ctx.strokeStyle = colors.trail; ctx.lineWidth = 1; ctx.stroke();
          ctx.font = `600 ${FS}px ${MONO}`; ctx.fillStyle = colors['sheet-ink'];
          ctx.fillText(f.value, x + padX, base);
          x += w; c = f.end;
        }
        if (!cut) text(c, line.t.length);
        if (cut) { ctx.font = face['']; ctx.fillStyle = colors['sheet-soft']; ctx.fillText('…', x, base); }
      });
    }
    /** Where each premise of a rule starts, by its line in the block: the lines under `when`, as far
        in as the first of them, in order; a line further in goes on with the one before. */
    function premiseLines(b) {
      if (b.premiseAt) return b.premiseAt;
      const indent = t => t.length - t.trimStart().length, out = b.premiseAt = [];
      const w = b.lines.findIndex(t => t.trim() === 'when');
      if (w < 0) return out;
      let at = -1;
      for (let n = w + 1; n < b.lines.length; n++) {
        const t = b.lines[n];
        if (!t.trim() || t.trim().startsWith('#')) continue;
        const i = indent(t);
        if (i <= indent(b.lines[w])) break;
        if (at < 0) at = i;
        if (i === at) out.push(n);
      }
      return out;
    }
    /** A quiet check beside each premise of a rule that holds, as far as its variables are bound:
        in the indent before the line, so the line itself is left as it is. */
    function heldMarks(s, held, LH, cw) {
      const at = premiseLines(s.block);
      ctx.save();
      ctx.strokeStyle = colors['trail-said-ink']; ctx.globalAlpha = 0.7;
      ctx.lineWidth = Math.max(1, LH * 0.075); ctx.lineCap = 'round'; ctx.lineJoin = 'round';
      for (const k of held) {
        const li = s.lines.findIndex(l => l.n === at[k]);
        if (li < 0) continue;
        const line = s.lines[li], ind = line.t.length - line.t.trimStart().length;
        if (ind < 2) continue;
        const mid = s.y + LH * (li + (s.again ? 1 : 0) + 0.5), w = cw * 0.9, x = CODE_L + (ind - 1.6) * cw;
        ctx.beginPath();
        ctx.moveTo(x, mid);
        ctx.lineTo(x + w * 0.35, mid + w * 0.35);
        ctx.lineTo(x + w, mid - w * 0.45);
        ctx.stroke();
      }
      ctx.restore();
    }
    /** A declaration's parameters, as its first line writes them: each its name and type, where it
        starts on the line and how long its name is; and its value, if it has one. Null for what is not
        a fact or a stub. */
    function declaration(b) {
      let n = 0, line = b.lines[0], m = /^(fact|stub|term)\s+(\w+)\s*\(/.exec(line.trim());
      if (!m && b.concludes && b.concludedOn !== undefined) {     // a rule: what it concludes, as a goal to work out
        n = b.concludedOn; line = b.lines[n];
        const h = new RegExp('^\\s*(' + b.concludes + ')\\s*\\(', 'i').exec(line);
        if (h) m = [h[0], 'term', h[1]];
      }
      if (!m) return null;
      const start = line.indexOf(m[2] + '(') + m[2].length + 1, out = [];
      let depth = 0, from = start, i = start;
      for (; i < line.length; i++) {
        const c = line[i];
        if (c === '(') depth++;
        else if (c === ')') { if (!depth) break; depth--; }
        else if (c === ',' && !depth) { out.push([from, i]); from = i + 1; }
      }
      if (i > from) out.push([from, i]);
      const params = out.map(([a, z]) => {
        const text = line.slice(a, z), lead = text.length - text.trimStart().length, [name, ...type] = text.trim().split(':');
        return { name: name.trim(), type: type.join(':').trim(), at: a + lead, len: name.trim().length };
      }).filter(p => p.name);
      const v = /^\s*=\s*(\w+)/.exec(line.slice(i + 1));
      const value = v ? { name: v[1], at: i + 1 + v[0].indexOf(v[1]), len: v[1].length } : null;
      return { kind: m[1], pred: m[2], params, value, n };
    }
    /** While a ledger is chosen, each parameter of a fact's declaration, and its value, can be tapped,
        to state the fact: where each lies is kept, for a tap to find. */
    function params(sheet, s, LH, cw, facts) {
      const d = s.block.decl === undefined ? (s.block.decl = declaration(s.block)) : s.block.decl;
      if (!d || (d.kind !== 'term' && !facts)) return;
      const li = s.lines.findIndex(l => l.n === d.n), first = s.lines[li];
      if (!first || first.from !== 0) return;
      const top = s.y + LH * (li + (s.again ? 1 : 0));
      const reach = first.from + first.t.length - first.pad;
      const spec = { pred: d.pred, stub: d.kind === 'stub', term: d.kind === 'term', params: d.params.map(p => ({ name: p.name, type: p.type })),
                     value: d.kind === 'term' ? null : d.value && d.value.name };
      // each one to be filled in, underlined, dashed, so that it reads as a slot without a hover
      ctx.save();
      const onePx = dpr / (ctx.getTransform().a || 1);            // a pixel on the screen, here
      ctx.strokeStyle = colors.trail; ctx.globalAlpha = 0.85; ctx.lineWidth = Math.max(LH * 0.07, 1.5 * onePx);
      ctx.setLineDash([Math.max(LH * 0.2, 4 * onePx), Math.max(LH * 0.13, 3 * onePx)]);
      const at = (col, len, slot) => {
        if (col + len > reach) return;
        const x = CODE_L + (col - first.from + first.pad) * cw;
        ctx.beginPath(); ctx.moveTo(x, top + LH * 0.9); ctx.lineTo(x + len * cw, top + LH * 0.9); ctx.stroke();
        trail.hits.push({ x: sheet.x + x - 2, y: sheet.y + top, w: len * cw + 4, h: LH, kind: 'param', slot, decl: spec });
      };
      d.params.forEach((p, i) => at(p.at, p.len, i));
      if (d.value && d.kind !== 'term') at(d.value.at, d.value.len, 'value');
      ctx.restore();
    }
    /** A declaration filled in: from the name on, its first line written again for each question still
        asked of the fact, the arguments known in pills and each left open a slot named for it, to be
        tapped and filled in, with what answers it all at once (yes, no, none) at the end; and under it,
        each answer the ledger chosen gives, its arguments and value in pills, a pill to be tapped to
        answer it again and an ✕ to take it back; an answer no as `not`, with _ where it was left open.
        As many as the block has lines for, the last saying how many more there are. Where something is
        still asked, the lines under it are left to be read, the gloss and what it asks; where nothing
        is, all of them are written over. Where each slot, pill and ✕ lies is kept, for a tap to find. */
    /** The rows written over a fact's declaration, laid out: each question still asked (its answers
        so far in its open slot, where it asks for more, and its line running on under it where they
        are too many for one), then each answer given and each no. For each row, its pieces and where
        each lies, and how many lines it takes. */
    function layoutRows(s, a, asking, cw) {
      const text = s.lines[0] ? s.lines[0].t : '';
      const name = (s.block.lines[0].match(/^\w+\s+(\w+)\s*\(/) || [])[1] || (a && a.pred) || '';
      const x0 = CODE_L + Math.max(0, text.indexOf(name + '(')) * cw, right = SHEET - CODE_R + 8;
      const padX = cw * 0.6, gap = cw * 0.2;
      const pending = (asking || []).map(q => Object.assign({ ask: true }, q));
      const answers = a ? [...a.rows.map(r => Object.assign({ no: false }, r)), ...a.nos.map(n => Object.assign({ no: true }, n))] : [];
      // each question, and under it the answers it has had (those that agree with what it knows);
      // then the answers no question still asks
      const taken = new Set(), order = [], spare = new Set();
      for (const q of pending) {
        order.push(q);
        let had = 0;
        for (const r of answers) {
          if (taken.has(r) || r.args.length !== q.args.length) continue;
          if (q.args.every((v, i) => v.value === null || v.value === undefined || String(v.value) === String(r.args[i]))) { taken.add(r); order.push(r); had++; }
        }
        // what may be left out, where there is not room: a question that may be left blank, with no
        // answer under it; never an answer, nor what the goal needs
        if (!q.required && !q.tmpl && !had && !(q.inline && q.inline.length)) spare.add(q);
        if (q.more && !q.given) q.given = had;   // a list asked for: how many items it has had
      }
      for (const r of answers) if (!taken.has(r)) order.push(r);
      const rows = order.map(row => {
        const pieces = [], ink = row.no ? 'sheet-soft' : 'sheet-ink';
        const word = (t, color, weight) => pieces.push({ k: 'word', t, color: color || ink, weight, w: t.length * cw });
        const pill = (t, look, hit) => pieces.push({ k: 'pill', t, look, hit, w: Math.max(3, t.length) * cw + 2 * padX + 2 * gap });
        if (row.no) word('not ', 'sheet-kw', 600);
        word(name, row.no ? 'sheet-soft' : 'sheet-head', 600);
        word('(');
        row.args.forEach((v, j) => {
          if (j) word(', ');
          if (row.ask) {
            const slot = { kind: 'slot', key: row.key, slot: j };
            if (v.draft) pill(v.draft, 'draft', slot);
            else if (v.value !== null && v.value !== undefined) pill(String(v.value), 'known', slot);
            else {
              for (const g of row.inline || []) {
                pill(g.text, 'given', { kind: 'again', id: g.id, slot: j });
                pieces.push({ k: 'x', hit: { kind: 'drop', id: g.id }, w: cw * 1.8 });
              }
              // where one argument is left to name, the next answer is another of it
              const one = row.args.filter(w => w.value === null || w.value === undefined).length === 1;
              pill(row.more && one ? `another ${v.name}` : v.name, 'slot', slot);
            }
          } else if (v === null) word('_');
          else pill(v, row.no ? 'no' : 'given', row.goal ? null : { kind: 'again', id: row.id, slot: j });
        });
        word(')');
        if (row.ask && row.value) { word(' = '); pill(row.value.draft || row.value.name, row.value.draft ? 'draft' : 'slot', { kind: 'slot', key: row.key, slot: 'value' }); }
        else if (!row.ask && row.value !== null && row.value !== undefined && !row.no) { word(' = '); pill(row.value, row.goal && row.value === '?' ? 'slot' : 'given', row.goal ? null : { kind: 'again', id: row.id, slot: 'value' }); }
        // what lies at the end of the first line: the chips that answer a question, and how many it
        // has been given; or the ✕ that takes an answer back
        const given = row.ask && row.more && row.given ? `${row.given} given` : '';
        const tail = row.ask ? row.chips.reduce((w, c) => w + c.label.length * cw + 2 * padX + cw * 0.8, cw * 0.5) + (given ? (given.length + 1) * cw : 0)
          : row.keep ? cw : cw * 3.6;
        // a question runs on to the lines under it; an answer is cut short
        let x = row.no ? x0 - 4 * cw : x0, line = 0, cut = false;
        const placed = [];
        for (const p of pieces) {
          if (x + p.w > (line ? right - cw : right - tail)) {
            if (row.ask && x > x0 + 8 * cw && x0 + 4 * cw + p.w <= right - cw) { line++; x = x0 + 4 * cw; }
            else { cut = true; break; }
          }
          placed.push(Object.assign({ x, line }, p));
          x += p.w;
        }
        return { row, placed, lines: line + 1, cut, end: x, given, spare: spare.has(row) };
      });
      return { name, x0, right, padX, gap, rows, pending: pending.length };
    }
    function factRows(sheet, s, a, asking, FS, LH, cw) {
      const lay = layoutRows(s, a, asking, cw), { x0, right, padX, gap } = lay, room = s.lines.length;
      // as many as the block has lines for, and a line to say what more there is, where there is
      let shown = [], used = 0, more = '';
      // where they are too many: first the questions that may be left blank and have no answers go,
      // from the last, until the rest and a line to say so fit
      let keep = lay.rows.slice();
      const count = rs => rs.reduce((n, r) => n + r.lines, 0);
      for (let i = keep.length - 1; i >= 0 && count(keep) > room; i--) if (keep[i].spare && keep.length > 1) keep.splice(i, 1);
      if (keep.length < lay.rows.length) while (count(keep) + 1 > room) {
        const i = keep.map(r => r.spare).lastIndexOf(true);
        if (i < 0 || keep.length <= 1) break;
        keep.splice(i, 1);
      }
      for (const r of keep) { if (used + r.lines > room) break; shown.push(r); used += r.lines; }
      if (shown.length < lay.rows.length) {
        while (shown.length > 1 && used + 1 > room) used -= shown.pop().lines;
        if (!shown.length && lay.rows.length) { shown = [lay.rows[0]]; used = lay.rows[0].lines; }
        const asked = lay.pending - shown.filter(r => r.row.ask).length;
        const blank = lay.rows.filter(r => !shown.includes(r)).every(r => r.spare);
        more = asked > 0 ? `+${asked} more to ask${blank ? ', which may be left blank' : ''}` : `+${lay.rows.length - shown.length} more, on the ledger`;
      }
      const lines = used + (more ? 1 : 0), pending = lay.pending;
      const tint = colors[shown.some(r => r.row.ask && !r.row.tmpl && r.row.required) ? 'trail-ask' : shown.some(r => r.row.ask && !r.row.tmpl) ? 'trail-ask-optional' : pending ? 'trail-way' : shown.some(r => r.row.goal) ? 'trail-goal' : 'trail-said'];
      // what was written there, put out of sight: the first line from the name on (from the keyword,
      // where a no comes first), and the lines under it that these take, or all of them
      const from = shown[0] && shown[0].row.no ? Math.max(CODE_L, x0 - 5 * cw) : x0;
      ctx.fillStyle = tint;
      ctx.fillRect(from - 2, s.y, right - from + 2, LH);
      const under = pending ? lines - 1 : room - 1;
      if (under > 0) ctx.fillRect(CODE_L - 8, s.y + LH, right - CODE_L + 8, under * LH);
      const PH_ = LH * 0.84;
      let at = 0;                               // the line each row starts on
      for (const { row, placed, lines: n, cut, end, given } of shown) {
        const lineTop = i => s.y + LH * (at + i);
        for (const p of placed) {
          const top = lineTop(p.line), base = top + LH * 0.78, mid = top + LH / 2;
          if (p.k === 'word') {
            ctx.font = `${p.weight || 400} ${FS}px ${MONO}`; ctx.fillStyle = colors[p.color] || colors['sheet-ink'];
            ctx.fillText(p.t, p.x, base);
          } else if (p.k === 'x') {
            ctx.font = `400 ${FS * 0.9}px ${SANS}`; ctx.fillStyle = colors['sheet-soft']; ctx.textAlign = 'center';
            ctx.fillText('✕', p.x + p.w / 2, base);
            ctx.textAlign = 'left';
            trail.hits.push(Object.assign({ x: sheet.x + p.x, y: sheet.y + top, w: p.w, h: LH }, p.hit));
          } else {
            // a pill: a value given (solid), or a slot left open (dashed, its name, or what is drafted in it)
            const x = p.x + gap, w = p.w - 2 * gap, look = p.look;
            ctx.beginPath(); ctx.roundRect(x, mid - PH_ / 2, w, PH_, PH_ / 2);
            if (look === 'slot' || look === 'draft') {
              ctx.fillStyle = colors.sheet; ctx.fill();
              ctx.setLineDash([3, 2]); ctx.strokeStyle = colors.trail; ctx.lineWidth = 1.2; ctx.stroke(); ctx.setLineDash([]);
            } else {
              ctx.fillStyle = look === 'no' ? colors.sheet : look === 'known' ? colors['sheet-lit'] : colors['trail-said'];
              ctx.fill();
              ctx.strokeStyle = look === 'no' || look === 'known' ? colors['sheet-soft'] : colors['trail-said-ink']; ctx.lineWidth = 1; ctx.stroke();
            }
            ctx.font = `${look === 'slot' ? 'italic 400' : look === 'given' || look === 'draft' ? 600 : 400} ${FS}px ${MONO}`;
            ctx.fillStyle = look === 'slot' || look === 'no' ? colors['sheet-soft'] : colors['sheet-ink'];
            ctx.fillText(p.t, x + padX, base);
            if (p.hit) trail.hits.push(Object.assign({ x: sheet.x + x, y: sheet.y + mid - PH_ / 2, w, h: PH_ }, p.hit));
          }
        }
        const last = placed.length ? placed[placed.length - 1].line : 0;
        if (cut) { ctx.font = `400 ${FS}px ${MONO}`; ctx.fillStyle = colors['sheet-soft']; ctx.fillText('…', end, lineTop(last) + LH * 0.78); }
        // at the end of the first line: what answers the question at once, and how many it has been
        // given; or, after an answer, the ✕ that takes it back
        const top = lineTop(0), base = top + LH * 0.78, mid = top + LH / 2;
        let edge = right - cw * 0.5;
        if (row.ask) {
          for (const chip of [...row.chips].reverse()) {
            const w = chip.label.length * cw + 2 * padX;
            edge -= w;
            ctx.beginPath(); ctx.roundRect(edge, mid - PH_ / 2, w, PH_, 3);
            ctx.fillStyle = colors.sheet; ctx.fill(); ctx.strokeStyle = colors['sheet-kw']; ctx.lineWidth = 1; ctx.stroke();
            ctx.font = `600 ${FS}px ${SANS}`; ctx.fillStyle = colors['sheet-kw']; ctx.textAlign = 'right';
            ctx.fillText(chip.label, edge + w - padX, base);
            ctx.textAlign = 'left';
            trail.hits.push({ x: sheet.x + edge, y: sheet.y + mid - PH_ / 2, w, h: PH_, kind: 'chip', key: row.key, act: chip.act });
            edge -= cw * 0.8;
          }
          if (given) {
            ctx.font = `italic 400 ${FS}px ${SANS}`; ctx.fillStyle = colors['sheet-soft']; ctx.textAlign = 'right';
            ctx.fillText(given, edge - cw * 0.4, base);
            ctx.textAlign = 'left';
          }
        } else if (!row.keep) {
          const xw = cw * 2.2, xx = Math.min(edge - xw, end + cw * 1.2);
          ctx.font = `400 ${FS}px ${SANS}`; ctx.fillStyle = colors['sheet-soft']; ctx.textAlign = 'center';
          ctx.fillText('✕', xx + xw / 2, base);
          ctx.textAlign = 'left';
          trail.hits.push({ x: sheet.x + xx, y: sheet.y + top, w: xw, h: LH, kind: row.goal ? 'dropgoal' : 'drop', id: row.id });
        }
        at += n;
      }
      if (more) {
        ctx.font = `italic 400 ${FS}px ${MONO}`; ctx.fillStyle = colors['sheet-soft'];
        ctx.fillText(more, x0, s.y + LH * at + LH * 0.78);
      }
    }

    /** A thread from the words on the page to the cite on the sheet, for each cite that is lit. */
    function threads() {
      ctx.strokeStyle = ctx.fillStyle = colors.pen; ctx.lineWidth = 1.6;
      for (const link of lit.links) {
        const e = ends(link);
        if (!e) continue;
        const x1 = sx(e.words.x), y1 = sy(e.words.y), x2 = sx(e.line.x), y2 = sy(e.line.y), dx = Math.max(20, Math.abs(x2 - x1) * 0.45);
        ctx.beginPath(); ctx.moveTo(x1, y1); ctx.bezierCurveTo(x1 + dx, y1, x2 - dx, y2, x2, y2); ctx.stroke();
        ctx.beginPath(); ctx.arc(x1, y1, 2.6, 0, 7); ctx.fill();
      }
    }

    // ---- the way from a goal down the rules to what is still to be asked

    // A goal being worked out: its block, each rule on the way down from it, and each fact still to be
    // asked, tinted on their sheets and tied by threads, parent to child. The way to the question
    // chosen is drawn strongest. { kinds: block -> 'goal' | 'way' | 'ask', edges: [{ a, b, current }],
    // asks: block -> [question ids], current: { blocks } }
    // said: block -> what the ledger chosen says of the fact it declares, { rows: [{ label, value }], nos: [label] }
    // asking: block -> the questions it asks, each { key, pred, args: [{ value, name, draft }], value: { name, draft } | null, chips: [{ label, act }] }
    // bound: block -> what its variables are bound to; goalRows: block -> the goals written by it, each
    // { key, args, value } (value null while it is still worked out)
    const trail = { kinds: new Map(), edges: [], asks: new Map(), current: null, sheet: null, said: new Map(), asking: new Map(),
                    bound: new Map(), goalRows: new Map(), optional: new Set(), hits: [], selected: null, dots: [] };
    /** Where a block lies on its own sheet, if it is set on one: its sheet, and the item there. */
    function lies(b) {
      for (const sheet of sheets.get(b.home) || []) for (const item of sheet.blocks)
        if (item.block === b && !item.again) return { sheet, item };
      return null;
    }
    /** Where a thread meets a block: at the left of its first line, or at the right, for one that
        comes from a column to the right, so that it does not run across the words. */
    function knot(b, right) {
      const at = lies(b);
      return at && { x: at.sheet.x + (right ? SHEET - CODE_R + 16 : CODE_L - 16), y: at.sheet.y + at.item.y + CODE_LH * 0.45 };
    }
    /** The trail, as the page has worked it out: the goal's place, and for each question its id, the
        places of the rules it is come to by, and the place of its own declaration; or null, none. */
    plane.setTrail = t => {
      trail.kinds = new Map(); trail.edges = []; trail.asks = new Map(); trail.current = null; trail.sheet = t ? t.sheet || null : null;
      trail.said = new Map(); trail.asking = new Map(); trail.bound = new Map(); trail.goalRows = new Map(); trail.optional = new Set();
      if (t) {
        const block = p => p && blockAt(p.path, p.line) ? blockAt(p.path, p.line).b : null;
        // the goals: each at the term or rule it is written by, filled in there with what it comes to
        const goals = (t.goals || [{ at: t.goal }]).map(g => Object.assign({}, g, { b: block(g.at) }));
        const goal = goals.length ? goals[0].b : null, seen = new Map();
        for (const g of goals) {
          if (!g.b) continue;
          trail.kinds.set(g.b, 'goal');
          const d = g.b.decl === undefined ? (g.b.decl = declaration(g.b)) : g.b.decl;
          if (g.args && d && d.n === 0) {           // a term's declaration, filled in; a rule's line says it already
            if (!trail.goalRows.has(g.b)) trail.goalRows.set(g.b, []);
            trail.goalRows.get(g.b).push(g);
          }
        }
        const needed = new Map();               // a block asked: whether any question asked there is needed
        for (const q of t.questions) {
          const from = goals[q.goal || 0] ? goals[q.goal || 0].b : goal;
          const asked = block(q.at), way = [from, ...q.chain.map(block), asked].filter(Boolean);
          const mine = q.id === t.current;
          way.forEach((b, i) => {
            if (b === asked && trail.kinds.get(b) !== 'goal') trail.kinds.set(b, 'ask');
            else if (!trail.kinds.has(b)) trail.kinds.set(b, 'way');
            if (!i || way[i - 1] === b) return;
            const key = way[i - 1].id + '>' + b.id;
            let e = seen.get(key);
            if (!e) { e = { a: way[i - 1], b, current: false }; seen.set(key, e); trail.edges.push(e); }
            if (mine) e.current = true;
          });
          if (asked) { if (!trail.asks.has(asked)) trail.asks.set(asked, []); trail.asks.get(asked).push(q.id); needed.set(asked, (needed.get(asked) || false) || !!q.required); }
          if (mine) trail.current = { blocks: new Set(way) };
        }
        for (const [b, need] of needed) if (!need) trail.optional.add(b);   // asked, but it may be left blank
        trail.edges.sort((x, y) => x.current - y.current);      // the way chosen, drawn last, over the rest
        // what the ledger says, on the declaration of each fact it answers
        for (const a of t.said || []) {
          const b = declared.get(String(a.pred).toLowerCase());
          if (!b) continue;
          trail.said.set(b, Object.assign({ name: b.declares }, a, { name: (b.lines[0].match(/^\w+\s+(\w+)\s*\(/) || [])[1] || a.pred }));
          if (!trail.kinds.has(b)) trail.kinds.set(b, 'said');
        }
        // what each rule on the way binds its variables to, to be written in its lines
        for (const bnd of t.bound || []) {
          const b = block(bnd);
          if (b && !trail.bound.has(b)) trail.bound.set(b, { env: bnd.env, held: bnd.held || [] });
        }
        // what is still asked, to be answered on the declaration of the fact it asks for
        for (const a of t.asking || []) {
          const b = declared.get(String(a.pred).toLowerCase());
          if (!b) continue;
          if (!trail.asking.has(b)) trail.asking.set(b, []);
          trail.asking.get(b).push(a);
        }
      }
      if (trail.selected && !trail.kinds.has(trail.selected)) trail.selected = null;
      makeRoom();
      draw();
    };
    // Room for what a fact is asked: its rows take its first line and as many lines under it as there
    // are rows more, its description pushed down below them, and the blocks under it on its sheet with
    // it, as far as the sheet has room. A sheet is set back as it was once nothing is asked on it.
    const roomy = new Set();                    // the sheets with room made on them
    const blank = { t: '', n: 0, first: false, from: 0, pad: 0, blank: true };
    function makeRoom() {
      const rows = new Map();                   // block -> the lines its rows take
      const touched = new Set(roomy);
      for (const [b, qs] of trail.asking) {
        const l = lies(b);
        if (!l) continue;
        touched.add(l.sheet);
        const lay = layoutRows(l.item.base ? Object.assign({}, l.item, { lines: l.item.base.lines }) : l.item, trail.said.get(b), qs, CW);
        rows.set(b, lay.rows.reduce((n, r) => n + r.lines, 0));
      }
      roomy.clear();
      for (const sheet of touched) {
        const items = sheet.blocks;
        for (const it of items) if (!it.base) it.base = { y: it.y, lines: it.lines, h: it.h };
        const firstOf = it => it.base.lines.filter(l => l.n === 0).length;
        const extra = items.map(it => it.again ? 0 : Math.max(0, (rows.get(it.block) || 0) - firstOf(it)));
        // no more than the sheet has room for
        const free = Math.floor((PH - 14 - TOP - items.reduce((h, it) => h + it.base.h, 0) - GAP * (items.length - 1)) / CODE_LH);
        let over = extra.reduce((x, y) => x + y, 0) - Math.max(0, free);
        for (let i = extra.length - 1; over > 0 && i >= 0; i--) { const cut = Math.min(extra[i], over); extra[i] -= cut; over -= cut; }
        // each block where it was, or under the one above; then up, where the last runs past the foot
        let y = -Infinity;
        items.forEach((it, i) => {
          const n = firstOf(it);
          it.lines = extra[i] ? [...it.base.lines.slice(0, n), ...Array(extra[i]).fill(blank), ...it.base.lines.slice(n)] : it.base.lines;
          it.h = it.base.h + extra[i] * CODE_LH;
          it.y = Math.max(it.base.y, y);
          y = it.y + it.h + GAP;
        });
        let limit = Math.max(PH - 14, ...items.map(it => it.base.y + it.base.h));   // a block already past the foot stays
        for (let i = items.length - 1; i >= 0; i--) {
          const it = items[i];
          it.y = Math.max(TOP, Math.min(it.y, limit - it.h));
          limit = it.y - GAP;
        }
        for (const it of items) {
          if (it.picture && (it.picture.top !== it.y - CODE_LH * sheet.f || it.lines !== it.picture.lines)) letGo(it);
          if (it.y !== it.base.y || it.lines !== it.base.lines) roomy.add(sheet);
        }
      }
    }
    /** Where on the canvas a block a line of a file is written in lies: its first line's left and
        top, and the right of its sheet, in canvas pixels; null if it is set on no sheet. */
    plane.spotOf = (path, line) => {
      const at = blockAt(path, line), l = at && lies(at.b);
      if (!l) return null;
      return { x: sx(l.sheet.x + CODE_L), y: sy(l.sheet.y + l.item.y), right: sx(l.sheet.x + SHEET), bottom: sy(l.sheet.y + l.item.y + l.item.h), k: cam.k };
    };
    /** Go to the block a line of a file is written in, without a new place in the history: its sheet
        large enough to read, its left edge `room.l` pixels in from the left of the canvas, and the
        block a quarter of the way down, so that a card can lie beside the sheet. */
    plane.flyToLine = (path, line, room) => {
      const at = blockAt(path, line), l = at && lies(at.b);
      if (!l) return false;
      const left = (room && room.l) || 0, right = (room && room.r) || 0;
      const k = Math.min(0.8, Math.max(0.42, (vw - left - right - 40) / (SHEET + 60)));
      lit.flash = { block: at.b };
      setTimeout(() => { lit.flash = null; draw(); }, 2400);
      goTo({ k, x: l.sheet.x - 24 - left / k, y: l.sheet.y + l.item.y - Math.min(vh * 0.22, 160) / k });
      return true;
    };
    /** Every block on the trail in view. */
    plane.flyToTrail = () => {
      const pts = [...trail.kinds].filter(([, kind]) => kind !== 'said').map(([b]) => knot(b)).filter(Boolean);
      if (!pts.length) return;
      const x0 = Math.min(...pts.map(p => p.x)) - 60, y0 = Math.min(...pts.map(p => p.y)) - 80;
      const x1 = Math.max(...pts.map(p => p.x)) + SHEET, y1 = Math.max(...pts.map(p => p.y)) + 300;
      plane.flyTo({ x: x0, y: y0, w: x1 - x0, h: y1 - y0 }, 0.95);
    };
    function trailThreads(k) {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.lineCap = 'round';
      const sel = trail.selected;
      // the threads of the block selected, and only those: each from the dot on the right of what
      // rests on something to the dot on the left of what it rests on
      for (const e of trail.edges) {
        if (!sel || (e.a !== sel && e.b !== sel)) continue;
        const a = knot(e.a, true), b = knot(e.b, false);
        if (!a || !b) continue;
        const x1 = sx(a.x), y1 = sy(a.y), x2 = sx(b.x), y2 = sy(b.y);
        if (Math.max(x1, x2) < -400 || Math.min(x1, x2) > vw + 400 || Math.max(y1, y2) < -400 || Math.min(y1, y2) > vh + 400) continue;
        const reach = Math.max(40, Math.min(Math.abs(x2 - x1) * 0.45 + 40, 220 * k + 60));
        // out, to what the block selected rests on; in, from what rests on it
        ctx.strokeStyle = e.a === sel ? colors['trail-out'] : colors.trail; ctx.globalAlpha = 0.9; ctx.lineWidth = e.current ? 2.6 : 1.8;
        ctx.beginPath(); ctx.moveTo(x1, y1); ctx.bezierCurveTo(x1 + reach, y1, x2 - reach, y2, x2, y2); ctx.stroke();
      }
      ctx.globalAlpha = 1;
      // the sheet the goal is worked out on, tied to the goal, where the goal is selected
      const on = trail.sheet && forms.find(f => f.id === trail.sheet);
      if (on && sel && trail.kinds.get(sel) === 'goal') {
        const g = knot(sel, true);
        if (g) {
          const x1 = sx(on.x), y1 = sy(on.y + Math.min(on.h / 2, 140)), x2 = sx(g.x), y2 = sy(g.y), dx = x2 - x1;
          ctx.strokeStyle = colors.trail; ctx.lineWidth = 2; ctx.globalAlpha = 0.9;
          ctx.setLineDash([8, 6]);
          ctx.beginPath(); ctx.moveTo(x1, y1); ctx.bezierCurveTo(x1 + dx * 0.45, y1, x2 - dx * 0.45, y2, x2, y2); ctx.stroke();
          ctx.setLineDash([]); ctx.globalAlpha = 1;
        }
      }
      // the dots: on the right of each block that rests on others, and on the left of each that
      // others rest on, where it has no mark there already; each lists those blocks when clicked
      trail.dots = [];
      const out = new Set(trail.edges.map(e => e.a)), into = new Set(trail.edges.map(e => e.b));
      const r = Math.max(3.5, Math.min(7, 16 * k));
      for (const b of trail.kinds.keys()) {
        for (const right of [true, false]) {
          if (!(right ? out : into).has(b)) continue;
          const p = knot(b, right);
          if (!p) continue;
          const x = sx(p.x), y = sy(p.y);
          if (x < -20 || x > vw + 20 || y < -20 || y > vh + 20) continue;
          const marked = !right && trail.kinds.get(b) !== 'way';
          trail.dots.push({ x, y, r: Math.max(r, marked ? Math.max(5, Math.min(11, 9 * k * 3)) : r), block: b, right });
          if (marked) continue;                  // its mark is its dot
          const ink = right ? colors['trail-out'] : colors.trail;     // the right, out; the left, in
          ctx.fillStyle = b === sel ? ink : colors.sheet; ctx.strokeStyle = ink; ctx.lineWidth = 1.6;
          ctx.beginPath(); ctx.arc(x, y, r, 0, 7); ctx.fill(); ctx.stroke();
        }
      }
      // the goal ringed, and each question a mark, however small its sheet is drawn
      for (const [b, kind] of trail.kinds) {
        if (kind === 'way') continue;
        const p = knot(b);
        if (!p) continue;
        const x = sx(p.x), y = sy(p.y);
        if (x < -20 || x > vw + 20 || y < -20 || y > vh + 20) continue;
        const r = Math.max(5, Math.min(11, 9 * k * 3)), mine = trail.current && trail.current.blocks.has(b);
        // a question the goal needs, solid; one that may be left blank, a ring
        const hollow = kind === 'ask' && trail.optional.has(b);
        ctx.fillStyle = hollow ? colors.sheet : kind === 'goal' ? colors.trail : kind === 'said' ? colors['trail-said-ink'] : colors['find-now'];
        ctx.strokeStyle = hollow ? colors['find-now'] : colors.sheet; ctx.lineWidth = hollow ? 2 : 1.5;
        ctx.beginPath(); ctx.arc(x, y, r * (mine && kind === 'ask' ? 1.25 : 1), 0, 7); ctx.fill(); ctx.stroke();
        if (r >= 7) {
          ctx.fillStyle = hollow ? colors['find-now'] : '#fff'; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
          ctx.font = `600 ${r * 1.25}px ${SANS}`;
          ctx.fillText(kind === 'goal' ? '★' : kind === 'said' ? '✓' : '?', x, y + 0.5);
          // a block that asks more than one thing says how many, by its mark
          const n = kind === 'ask' ? (trail.asks.get(b) || []).length : 0;
          if (n > 1) {
            const t = String(n), fs = r * 0.95, cx = x + r * 0.95, cy = y - r * 0.95;
            ctx.font = `700 ${fs}px ${SANS}`;
            const w = Math.max(fs * 1.25, ctx.measureText(t).width + fs * 0.6);
            ctx.fillStyle = colors.trail; ctx.strokeStyle = colors.sheet; ctx.lineWidth = 1.2;
            ctx.beginPath(); ctx.roundRect(cx - w / 2, cy - fs * 0.65, w, fs * 1.3, fs * 0.65); ctx.fill(); ctx.stroke();
            ctx.fillStyle = '#fff'; ctx.fillText(t, cx, cy + 0.5);
          }
          ctx.textAlign = 'left'; ctx.textBaseline = 'alphabetic';
        }
      }
    }

    function fade(v, a, b) { return Math.max(0, Math.min(1, (v - a) / (b - a))); }

    function labels(k, w) {
      ctx.textBaseline = 'middle';
      // chapters and subchapters, written on the table above the page each starts on
      const near = fade(w, 20, 30);
      if (near > 0 && w < 560) {
        ctx.textAlign = 'left';
        const size = Math.max(10, Math.min(13, w * 0.2));
        let lastRow = null, lastEnd = -1e9;
        for (let i = 0; i < parts.length; i++) {
          const p = parts[i];
          if (!p.sub || !p.pages) continue;
          const slot = p.page - 1, x = sx(xs[slot]), y = sy(ys[slot]);
          if (y < -20 || y > vh + 20 || x > vw) continue;
          if (ys[slot] !== lastRow) { lastRow = ys[slot]; lastEnd = -1e9; }
          if (x < lastEnd + 6) continue;
          let nextX = sx(W) + 400;
          for (let j = i + 1; j < parts.length; j++) {
            if (!parts[j].pages) continue;
            const other = parts[j].page - 1;
            if (ys[other] === ys[slot]) nextX = sx(xs[other]);
            break;
          }
          const short = p.subchap ? `${p.chap}·${p.subchap}` : `Ch. ${p.chap}`;
          ctx.font = `600 ${size}px ${SANS}`;
          const sw = ctx.measureText(short).width;
          ctx.font = `400 ${size}px ${SANS}`;
          let name = p.name;
          const room = nextX - x - sw - 22;
          if (ctx.measureText(name).width > room) {
            while (name.length > 3 && ctx.measureText(name + '…').width > room) name = name.slice(0, -1);
            name = name.length > 3 ? name.trimEnd() + '…' : '';
          }
          const nw = name ? ctx.measureText(name).width + 6 : 0;
          const ty = y - size * 0.5 - Math.max(2, GY * k * 0.5 - size * 0.5);
          if (x + sw + nw + 10 < 0) continue;
          ctx.globalAlpha = near;
          ctx.fillStyle = colors.desk;
          ctx.fillRect(x - 3, ty - size * 0.72, sw + nw + 8, size * 1.44);
          ctx.fillStyle = colors.ink; ctx.font = `600 ${size}px ${SANS}`; ctx.fillText(short, x, ty);
          if (name) { ctx.fillStyle = colors['ink-soft']; ctx.font = `400 ${size}px ${SANS}`; ctx.fillText(name, x + sw + 6, ty); }
          ctx.globalAlpha = 1;
          lastEnd = x + sw + nw + 8;
        }
      }
      ctx.textBaseline = 'alphabetic';
    }

    // ---- the hand on the table

    /** A slot, a pill, a chip or an ✕ on a filled-in declaration under a point on the canvas, if one
        is, with where it lies on the canvas. */
    const onCanvasRect = h => ({ x: sx(h.x), y: sy(h.y), w: h.w * cam.k, h: h.h * cam.k });
    function saidAt(mx, my) {
      const wx = cam.x + mx / cam.k, wy = cam.y + my / cam.k;
      for (let i = trail.hits.length - 1; i >= 0; i--) {
        const h = trail.hits[i];
        if (wx >= h.x && wx <= h.x + h.w && wy >= h.y && wy <= h.y + h.h) return Object.assign({}, h, { rect: onCanvasRect(h) });
      }
      return null;
    }
    /** A dot beside a block on the trail under a point on the canvas, as last drawn. */
    function dotAt(mx, my) {
      let best = null, far = Infinity;
      for (const d of trail.dots) {
        const off = Math.hypot(mx - d.x, my - d.y);
        if (off <= d.r + 5 && off < far) { best = d; far = off; }
      }
      return best;
    }
    /** The block on the trail under a point on the canvas, at any size: the whole of it. */
    function trailBlockAt(mx, my) {
      const wx = cam.x + mx / cam.k, wy = cam.y + my / cam.k;
      for (const b of trail.kinds.keys()) {
        const at = lies(b);
        if (!at) continue;
        const x = at.sheet.x, y = at.sheet.y + at.item.y;
        if (wx >= x + CODE_L - 13 && wx <= x + SHEET - CODE_R + 13 && wy >= y - 6 && wy <= y + at.item.h + 6) return b;
      }
      return null;
    }
    /** What a dot leads to, listed: on the right, what the block rests on; on the left, what rests
        on it. The block is selected, so its threads are drawn. */
    function linked(dot, mx, my) {
      const b = dot.block;
      trail.selected = b; draw();
      const others = trail.edges.filter(e => (dot.right ? e.a : e.b) === b).map(e => dot.right ? e.b : e.a);
      const unique = [...new Set(others)];
      if (plane.onlinked) plane.onlinked({ block: described(b, 0, null), right: dot.right, kind: trail.kinds.get(b),
                                           items: unique.map(o => described(o, 0, null)) }, mx, my);
    }
    /** Where a question's slot lies on the canvas, as last drawn; null if it is not in view. */
    plane.slotAt = (key, slot) => {
      const h = trail.hits.find(h => h.kind === 'slot' && h.key === key && h.slot === slot);
      return h ? onCanvasRect(h) : null;
    };
    function under(mx, my) {
      const wx = cam.x + mx / cam.k, wy = cam.y + my / cam.k;
      for (const row of rows) {
        if (wy < row.y || wy > row.y + PH) continue;
        for (let s = row.from; s <= row.to; s++) {
          if (wx < xs[s] || wx > xs[s] + spread(s)) continue;
          const lx = wx - xs[s], ly = wy - row.y;
          if (lx <= PW) {
            const on = onPage.get(s);
            const links = on ? on.phrase.filter(({ r }) => lx >= r[1] && lx <= r[1] + r[3] && ly >= r[2] && ly <= r[2] + r[4]).map(q => q.link) : [];
            return { slot: s, y: ly, links };
          }
          const sheet = (sheets.get(s) || []).find(q => wx >= q.x && wx <= q.x + SHEET);
          // a block still to be asked about, on the trail, or the goal's, is taken whole, at any size
          const marked = sheet && sheet.blocks.find(item => !item.again && (trail.asks.has(item.block) || trail.kinds.get(item.block) === 'goal')
                                                         && ly >= item.y - 5 && ly <= item.y + item.h + 5);
          if (marked && trail.asks.has(marked.block)) return { slot: s, y: ly, links: [], asking: trail.asks.get(marked.block) };
          if (marked) return { slot: s, y: ly, links: [], goal: true };
          if (sheet && PW * cam.k >= 200) for (const item of sheet.blocks) {
            const i = Math.floor((ly - item.y) / CODE_LH) - (item.again ? 1 : 0), line = item.lines[i];
            const col = Math.floor((wx - sheet.x - CODE_L) / CW);
            if (!line || col < line.pad || col >= line.t.length) continue;
            const at = line.from + col - line.pad, lead = item.block.leads[line.n].find(l => at >= l.from && at < l.to);
            if (lead && (!lead.name || leadsOn(lead.name, item.block))) return { slot: s, y: ly, links: [], sheet, item, lead };
          }
          return { slot: s, y: ly, links: [] };
        }
      }
      return null;
    }

    /** Quoted words light with their cites; a cite lights with its words and shows the thread between
        them; a name or a label that leads to another block lights alone; a variable lights wherever
        its block writes it. */
    function hover(u) {
      const lead = u && u.lead ? { sheet: u.sheet, item: u.item, lead: u.lead } : null;
      const links = lead ? (lead.lead.link ? [lead.lead.link] : []) : u ? u.links : [];
      const same = (lead && lit.lead ? lead.item === lit.lead.item && lead.lead === lit.lead.lead : lead === lit.lead)
        && links.length === lit.links.size && links.every(l => lit.links.has(l));
      if (same) return;
      lit.lead = lead; lit.links = new Set(links);
      draw();
    }

    // ---- places, as an address names them

    // Each place a click takes you to has a name, for the address after its #: p25, the page; a file
    // and a line, rules/title26/sec1.brac:42, the Bracton written there; text/ and a file and a line,
    // the words the cite on that line quotes, with ~2 for its second cite. A click says where it is
    // going to plane.onnavigate before it goes, and plane.show goes to a place by its name.
    const announce = place => { if (plane.onnavigate) plane.onnavigate(place); };
    const lineOf = (b, n) => `${b.file.path}:${b.line + (n || 0)}`;
    function citeOf(link) {
      const b = blocks.find(x => x.links.includes(link)), k = b.links.filter(l => l.line === link.line).indexOf(link);
      return `text/${lineOf(b, link.line)}${k ? '~' + (k + 1) : ''}`;
    }
    /** The block a line of a file is written in, and which of its lines. */
    function blockAt(path, line) {
      const file = C.files.find(f => f.path === path);
      const b = file && file.blocks.find(x => line >= x.line && line < x.line + x.lines.length);
      return b ? { b, n: line - b.line } : null;
    }
    plane.show = place => {
      let m;
      if ((m = /^p(\d+)$/.exec(place))) { plane.toPage(+m[1]); return true; }
      if ((m = /^text\/(.+):(\d+)(?:~(\d+))?$/.exec(place))) {
        const at = blockAt(m[1], +m[2]), link = at && at.b.links.filter(l => l.line === at.n)[(+m[3] || 1) - 1];
        if (!link) return false;
        toWords(link);
        return true;
      }
      if ((m = /^(.+):(\d+)$/.exec(place))) {
        const at = blockAt(m[1], +m[2]);
        if (at) goToBlock(at.b, at.n);
        return !!at;
      }
      return false;
    };

    /** Go to a block where it lies, and to a line of it. */
    function goToBlock(target, line) {
      for (const sheet of sheets.get(target.home) || []) for (const item of sheet.blocks) {
        if (item.block !== target || item.again) continue;
        lit.flash = { block: target };
        setTimeout(() => { lit.flash = null; draw(); }, 2400);
        return flyToPoint(sheet.x + SHEET / 2, sheet.y + placeOf(item, line || 0, 0).y + Math.min(item.h, 240) / 3);
      }
    }
    /** Go to a block, and say so first. */
    function visitBlock(target, line) {
      announce(lineOf(target, line));
      goToBlock(target, line);
    }
    plane.goTo = entry => {
      if (trail.kinds.has(entry.block)) trail.selected = entry.block;    // on the trail: its threads drawn
      visitBlock(entry.block, entry.line);
    };
    /** Go to the block a line of a file is written in, as the interpreter names a rule: its file
        under the project root, and the line. Whether it is on a sheet. */
    /** Go to the block a line of a file is written in, as goToLine does, and ring it, as a block
        selected is, until a click elsewhere: where a link from outside the plane has brought you. */
    plane.pointTo = (path, line) => {
      const at = blockAt(path, line);
      if (!at) return false;
      trail.selected = at.b;
      visitBlock(at.b, at.n);
      return true;
    };
    plane.goToLine = (path, line) => {
      const at = blockAt(path, line);
      if (at) visitBlock(at.b, at.n);
      return !!at;
    };
    /** Search for a pattern, or for nothing. The blocks it finds, each as a list describes it, with
        the first line it finds something on and how many times. */
    plane.find = re => {
      Object.assign(found, { re, on: new Set(), hits: new Map(), blocks: new Set(), lines: new WeakMap(), current: null, busy: 0 });
      const out = [];
      if (re) for (const b of blocks) {
        const all = [...b.code.matchAll(re)];
        if (!all.length) continue;
        found.blocks.add(b);
        const line = b.code.slice(0, all[0].index).split('\n').length - 1;
        out.push(Object.assign(described(b, line), { count: all.length, text: b.lines[line], at: all[0].index - b.code.lastIndexOf('\n', all[0].index - 1) - 1, length: all[0][0].length }));
      }
      draw();
      return out;
    };
    /** Show what is left to do, or stop showing it. How much there is of each kind: stubs, rules
        whose law is unencoded, and facts that stand in for a rule. */
    plane.showTodo = on => { todo.shown = !!on; draw(); };
    plane.todoCounts = () => {
      const n = { stub: 0, unencoded: 0, defined: 0 };
      for (const b of todo.blocks) n[Array.isArray(b.todo) ? b.todo[0] : b.todo]++;
      return n;
    };
    /** Pages the search finds something on, as it reads on. */
    plane.foundOn = slots => { for (const s of slots) found.on.add(s); draw(); };
    /** Go to the n-th hit on a page, as near as the PDF lets it be found. */
    plane.toHit = (slot, n) => {
      const current = found.current = { slot, n }, known = found.hits.get(slot);
      const fly = hits => {
        if (found.current !== current) return;
        if (hits.length) flyToPoint(xs[slot] + PW / 2, ys[slot] + hits[Math.min(n, hits.length - 1)][0][1]);
        draw();
      };
      if (Array.isArray(known) && known.length) return fly(known);
      flyToPage(slot, PH * 0.3);                // the page at once, and the hit on it once it is placed
      if (!Array.isArray(known)) hitsOn(slot).then(fly);
    };
    plane.hasLine = (path, line) => !!blockAt(path, line);
    /** Go to the words a cite quotes, lit with the cite where it is written beside them. */
    function toWords(link) {
      const at = writtenAt(link);
      lit.lead = at ? { sheet: at.sheet, item: at.item, lead: leadOf(at.item, link) } : null;
      lit.links = new Set([link]);
      const e = ends(link);
      if (e) flyToPoint(e.words.x - 120, e.words.y);
    }

    /** What the names list says of a name: where it is defined and used, and, for one that rules
        conclude, its arguments as declared, so that it can be worked out. */
    function namesOf(name, u) {
      const here = u && u.item ? u.item.block : null, defined = definedBy(name), used = usedBy.get(name) || [];
      const decl = declared.get(name), rule = (concludes.get(name) || [])[0];
      let params = null;
      const inside = (text, n) => { const m = new RegExp(n + '\\s*\\(([^)]*)\\)', 'i').exec(text); return m ? m[1].split(',').map(a => a.trim().split(/\s*:/)[0]).filter(Boolean) : null; };
      if (decl) params = inside(decl.lines[0], name);
      if (!params && rule) params = inside(rule.lines[rule.concludedOn], name);
      const kind = decl ? firstWord(decl.lines[0]) : null;
      return { name, defines: !!(u && u.lead && u.lead.defines), defined: defined.map(b => described(b, 0, here)),
               used: used.map(x => described(x.block, x.line, here)), params: params || [],
               workable: !!rule || kind === 'term' };
    }
    plane.namesOf = name => namesOf(name, null);
    /** Where a name is declared, its fact, stub, term or judgment, as a file and a line; null if no
        sheet on the plane declares it. */
    plane.declaredAt = name => {
      const b = declared.get(String(name).toLowerCase());
      return b ? { path: b.file.path, line: b.line } : null;
    };

    /** A click on quoted words goes to the cite; on a cite, to its words; on a name or a label, to
        the block that defines it. */
    function follow(u, mx, my) {
      if (u.lead && u.lead.variable) return;
      if (u.lead && u.lead.block) return visitBlock(u.lead.block);
      if (u.lead && u.lead.name) {
        // a name with one other place to go goes there; with more, it lists where it is defined and
        // every block that reads it
        const name = u.lead.name, here = u.item.block, defined = definedBy(name), used = usedBy.get(name) || [];
        const elsewhere = [...defined.filter(d => d !== here).map(d => ({ block: d, line: 0 })), ...used.filter(x => x.block !== here)];
        if (!u.lead.defines && elsewhere.length === 1) return visitBlock(elsewhere[0].block, elsewhere[0].line);
        if (plane.onnames) plane.onnames(namesOf(name, u), mx, my);
        else if (defined.length) visitBlock(defined.find(b => b !== here) || defined[0]);
        return;
      }
      if (u.lead && !u.lead.link.passage) {     // a cite of law not printed here, to where it is published
        if (u.lead.link.url) window.open(u.lead.link.url, '_blank', 'noopener');
        return;
      }
      if (u.lead) {                             // a cite, to the words it quotes
        announce(citeOf(u.lead.link));
        lit.lead = { sheet: u.sheet, item: u.item, lead: u.lead };
        return toWords(u.lead.link);
      }
      const link = u.links[0], e = ends(link);    // quoted words, to the cite
      announce(lineOf(blocks.find(b => b.links.includes(link)), link.line));
      lit.lead = null;
      lit.links = new Set(u.links);
      if (e) flyToPoint(e.line.x + 260, e.line.y);
    }

    // Every pointer down on the table, on the canvas or on a form laid over it, where it is in canvas
    // pixels: so two fingers pinch wherever on the table each lands. A pointer that is still (one on a
    // form's field or control) moves nothing alone, but pinches with another.
    const pointers = new Map();
    let dragged = 0, pinch = 0;
    function press(id, x, y, still) {
      pointers.set(id, { x, y, still });
      dragged = 0; anim = null;
      if (pointers.size === 2) {
        const [a, b] = [...pointers.values()];
        pinch = Math.hypot(a.x - b.x, a.y - b.y);
        for (const p of pointers.values()) p.still = false;      // the finger left after the pinch moves the plane
        if (plane.onPinch) plane.onPinch();
      }
    }
    /** A pointer down has moved: two pinch, one pans. Whether it was a pointer down. */
    function moveTo(id, x, y) {
      const p = pointers.get(id);
      if (!p) return false;
      const dx = x - p.x, dy = y - p.y;
      p.x = x; p.y = y;
      dragged += Math.abs(dx) + Math.abs(dy);
      if (pointers.size === 2) {
        const [a, b] = [...pointers.values()], d = Math.hypot(a.x - b.x, a.y - b.y);
        if (pinch) zoomAt((a.x + b.x) / 2, (a.y + b.y) / 2, d / pinch);
        pinch = d;
        return true;
      }
      if (p.still) return true;
      cam.x -= dx / cam.k; cam.y -= dy / cam.k;
      clampView(); draw();
      canvas.style.cursor = 'grabbing';
      return true;
    }
    /** A pointer has come up: how many were down before it. */
    function release(id) {
      if (!pointers.has(id)) return 0;
      const was = pointers.size;
      pointers.delete(id);
      pinch = 0;
      canvas.style.cursor = 'grab';
      return was;
    }
    /** For a form over the canvas: its pointers, in canvas pixels, join the canvas's. */
    Object.assign(plane, { press, moveTo, release });

    canvas.addEventListener('pointerdown', e => {
      if (e.button === 2) return;               // a right click lists a name: it neither moves the plane nor follows
      canvas.setPointerCapture(e.pointerId);
      press(e.pointerId, e.offsetX, e.offsetY, false);
    });
    canvas.addEventListener('pointermove', e => {
      if (moveTo(e.pointerId, e.offsetX, e.offsetY)) return;
      const u = PW * cam.k >= 110 || trail.kinds.size ? under(e.offsetX, e.offsetY) : null;
      const leads = u && (u.lead || u.links.length);
      hover(leads ? u : null);
      canvas.style.cursor = saidAt(e.offsetX, e.offsetY) || u && (u.asking || u.goal) || leads && !(u.lead && u.lead.variable) ? 'pointer' : 'grab';
    });
    const lift = e => {
      const was = release(e.pointerId);
      if (was !== 1 || dragged >= 5 || e.type !== 'pointerup') return;
      const dot = dotAt(e.offsetX, e.offsetY);
      if (dot) return linked(dot, e.offsetX, e.offsetY);
      const said = saidAt(e.offsetX, e.offsetY);
      if (said && plane.onsaid) return plane.onsaid(said);
      const picked = trailBlockAt(e.offsetX, e.offsetY);
      if (picked !== trail.selected) { trail.selected = picked; draw(); }
      const u = under(e.offsetX, e.offsetY);
      // a click on what the trail marks asks it; anywhere else, the page may put away what it asks
      if (u && u.asking && plane.onasking) return plane.onasking(u.asking);
      if (u && u.goal && plane.ongoal) return plane.ongoal();
      if (plane.onspace) plane.onspace();
      if (!u) return;
      if (u.lead || u.links.length) follow(u, e.offsetX, e.offsetY);
      else if (PW * cam.k < 190) { announce(`p${u.slot + 1}`); flyToPage(u.slot, u.y); }   // a small page: come down to it
    };
    canvas.addEventListener('pointerup', lift);
    canvas.addEventListener('pointercancel', lift);
    canvas.addEventListener('pointerleave', () => hover(null));
    // a right click (a long press, where the browser makes one of it) on a name lists it, to be worked out
    canvas.addEventListener('contextmenu', e => {
      const u = PW * cam.k >= 110 ? under(e.offsetX, e.offsetY) : null;
      if (!u || !u.lead || !u.lead.name || !plane.onnames) return;
      e.preventDefault();
      plane.onnames(Object.assign(namesOf(u.lead.name, u), { work: true }), e.offsetX, e.offsetY);
    });
    canvas.addEventListener('wheel', e => {
      e.preventDefault();
      plane.wheel(e.offsetX, e.offsetY, e.deltaY, e.deltaMode, e.ctrlKey);
    }, { passive: false });
    canvas.addEventListener('dblclick', e => {
      const wx = cam.x + e.offsetX / cam.k, wy = cam.y + e.offsetY / cam.k, k = Math.min(maxK(), cam.k * 2.2);
      goTo({ k, x: wx - e.offsetX / k, y: wy - e.offsetY / k });
    });
    canvas.addEventListener('keydown', e => {
      const step = 90 / cam.k;
      if (e.key === 'ArrowLeft') cam.x -= step; else if (e.key === 'ArrowRight') cam.x += step;
      else if (e.key === 'ArrowUp') cam.y -= step; else if (e.key === 'ArrowDown') cam.y += step;
      else if (e.key === '+' || e.key === '=') return void goTo(zoomed(1.6));
      else if (e.key === '-' || e.key === '_') return void goTo(zoomed(1 / 1.6));
      else if (e.key === '0') return void plane.fit();
      else return;
      e.preventDefault(); anim = null; clampView(); draw();
    });

    // ---- starting

    function start() {
      readColors();
      atlas(C.levels[0], 0, true).pinned = true;   // every page, small: always something to show
      ready = true;
      resize();
      if (plane.onready) plane.onready();
    }

    new ResizeObserver(() => { if (ready) resize(); }).observe(canvas);
    const themed = () => { readColors(); draw(); };
    window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', themed);
    new MutationObserver(themed).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });

    const faces = Object.values(FONTS).concat([`600 12px ${SANS}`, `400 12px ${SANS}`, `600 40px ${SERIF}`, `400 40px ${SERIF}`]);
    const loaded = document.fonts && document.fonts.load
      ? Promise.all(faces.map(f => document.fonts.load(f).catch(() => null))) : Promise.resolve();
    Promise.race([loaded, new Promise(r => setTimeout(r, 2500))]).then(start);
    if (document.fonts) document.fonts.addEventListener('loadingdone', () => { inks++; if (ready) draw(); });

    return plane;
  }

  window.Plane = { create };
})();
