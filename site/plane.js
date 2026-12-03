/* The plane: every official page of a title laid out in rows on one surface, to pan and zoom, with a
   sheet of Bracton laid beside each page that has an encoded passage.

   window.CODE (data.js, written by build.py) names the title's parts, the Bracton blocks and where the
   passages they cite are printed. The pages themselves come from two places: pictures of them, many to
   a file, while they are small; and the official PDF, a few pages to a file, drawn here by pdf.js once
   they are large enough to read. */
(function () {
  'use strict';

  const C = window.CODE;
  const PW = 850, PH = PW * C.points[1] / C.points[0];      // a page, in the units used here
  const GX = 90, GY = 130, BREAK = 320, COLS = 76;          // between pages and rows; more above a subtitle
  const SHEET = PW, CODE_FS = 12.5, CODE_LH = 17.5, CODE_L = 50, CODE_R = 40;    // a sheet of Bracton is a page wide
  const SERIF = '"Source Serif 4", "Iowan Old Style", Georgia, serif';
  const SANS = '"IBM Plex Sans", "Helvetica Neue", Arial, sans-serif';
  const MONO = '"IBM Plex Mono", ui-monospace, Menlo, Consolas, monospace';
  const FONTS = { code: `400 ${CODE_FS}px ${MONO}`, codeBold: `600 ${CODE_FS}px ${MONO}`, codeItalic: `italic 400 ${CODE_FS}px ${MONO}` };   // loaded before the first sheet is set
  const PDFJS = 'https://cdnjs.cloudflare.com/ajax/libs/pdf.js/3.11.174/';
  const READ = [512, 1024, 2048];                           // the widths a page is drawn at from the PDF

  // ---- Bracton, coloured the way the editor grammar colours it

  const WORDS = new Set(('rule table fact term judgment event answer public use types link row when where not and or of for by ' +
    'attested otherwise unencoded overrides disapplies cites source sum min max count latest over').split(' '));
  const TOKEN = /(#.*$)|("(?:[^"\\]|\\.)*")|([A-Za-z_][\w]*)|(\s+)|(.)/g;

  function tokens(line, first) {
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
      if (!m[4]) i++;
      out.push({ t: m[0], k: kind });
    }
    return out;
  }

  // ---- the parts, the passages and the blocks

  const N = C.pages;
  const parts = C.parts.map((p, i) => Object.assign({ index: i }, p));
  const partOf = new Uint8Array(N);
  parts.forEach((p, i) => {
    const end = i + 1 < parts.length ? parts[i + 1].page : N + 1;
    p.pages = end - p.page;
    for (let s = p.page - 1; s < end - 1; s++) partOf[s] = i;
  });
  const passages = C.passages.map((p, i) => ({ id: i, sec: p.sec, cite: p.cite, wash: p.wash, slot: p.wash[0][0], blocks: [] }));
  const onPage = new Map();                     // slot -> the rectangles printed on it
  for (const p of passages) for (const r of p.wash) {
    if (!onPage.has(r[0])) onPage.set(r[0], { wash: [], phrase: [] });
    onPage.get(r[0]).wash.push({ r, p });
  }
  const blocks = [];
  C.files.forEach(file => file.blocks.forEach(b => {
    b.id = blocks.length;
    b.file = file;
    b.lines = b.code.split('\n');
    b.passages = [];
    for (const link of b.links) {
      link.passage = passages[link.p];
      if (!b.passages.includes(link.passage)) b.passages.push(link.passage);
      if (!link.passage.blocks.includes(b.id)) link.passage.blocks.push(b.id);
      for (const r of link.phrase || []) onPage.get(r[0]).phrase.push({ r, p: link.passage, block: b.id });
    }
    b.home = Math.min(...b.passages.map(p => p.slot));
    blocks.push(b);
  }));

  // ---- where everything lies: pages in rows, a new row for each subtitle, a sheet after an encoded page

  const beside = new Map();                     // slot -> where its sheet lies
  const xs = new Float64Array(N), ys = new Float64Array(N);
  const rows = [], groups = [];
  const W = COLS * (PW + GX) - GX;
  (function () {
    const sheeted = new Set(passages.map(p => p.slot));
    let x = 0, y = 0, sub = null, row = null, group = null;
    for (let s = 0; s < N; s++) {
      const part = parts[partOf[s]], wide = PW + (sheeted.has(s) ? GX + SHEET : 0);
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
      if (sheeted.has(s)) { beside.set(s, x); x += SHEET + GX; }
      if (y !== group.lastY) { group.rows++; group.lastY = y; }
      group.y1 = y + PH; group.lastX = x - GX;
    }
  })();
  const H = rows[rows.length - 1].y + PH;
  const TITLE = W * 0.046;                      // the height of the title's letters, on the plane
  const spread = s => beside.has(s) ? beside.get(s) + SHEET - xs[s] : PW;

  function create(canvas) {
    const ctx = canvas.getContext('2d');
    const meter = document.createElement('canvas').getContext('2d');
    const sheets = new Map();                   // slot -> { slot, x, y, blocks: [{ block, y, h, lines, again }] }
    const bounds = { x: 0, y: -TITLE * 2.7, w: W, h: H + TITLE * 2.7 };
    const colors = {};
    const lit = { block: -1, passages: new Set() };
    let dim = 1, dpr = 1, vw = 1, vh = 1, fitK = 0.01, ready = false, raf = 0, anim = null, tick = 0, moved = 0;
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

    // ---- the sheets of Bracton

    function measure(font, text) { meter.font = FONTS[font]; return meter.measureText(text).width; }

    function setSheets() {
      sheets.clear();
      const perLine = Math.floor((SHEET - CODE_L - CODE_R) / measure('code', 'M'));
      for (const b of blocks) {
        const seen = new Set();
        for (const p of b.passages) {
          if (seen.has(p.slot)) continue;
          seen.add(p.slot);
          if (!sheets.has(p.slot)) sheets.set(p.slot, { slot: p.slot, x: beside.get(p.slot), y: ys[p.slot], blocks: [] });
          const lines = [];
          b.lines.forEach((text, n) => {
            let rest = text, first = true;
            const hang = ' '.repeat(Math.min(8, text.length - text.trimStart().length + 4));
            while (rest.length > perLine) {
              let cut = rest.lastIndexOf(' ', perLine);
              if (cut < 20) cut = perLine;
              lines.push({ t: rest.slice(0, cut), n, first: first && n === 0 });
              rest = hang + rest.slice(cut).trimStart();
              first = false;
            }
            lines.push({ t: rest, n, first: first && n === 0 });
          });
          const here = b.passages.filter(q => q.slot === p.slot);
          sheets.get(p.slot).blocks.push({ block: b, want: Math.min(...here.map(q => q.wash[0][2])) - CODE_LH * 0.3,
                                           lines, again: p.slot !== b.home });
        }
      }
      for (const sheet of sheets.values()) {
        sheet.blocks.sort((a, b) => a.want - b.want || a.block.id - b.block.id);
        const top = 104, count = b => b.lines.length + (b.again ? 1 : 0);
        const all = sheet.blocks.reduce((sum, b) => sum + count(b) + 0.9, -0.9) * CODE_LH;
        sheet.f = Math.min(1, (PH - 60 - top) / all);           // more than fits is set smaller
        const gap = CODE_LH * 0.9 * sheet.f;
        let y = top;
        for (const s of sheet.blocks) {
          s.h = count(s) * CODE_LH * sheet.f;
          s.y = Math.max(y, s.want);
          y = s.y + s.h + gap;
        }
        let limit = PH - 60;                       // if they run off the foot, push them back up
        for (let i = sheet.blocks.length - 1; i >= 0; i--) {
          const s = sheet.blocks[i];
          s.y = Math.max(top, Math.min(s.y, limit - s.h));
          limit = s.y - gap;
        }
      }
    }
    /** Where a line of a block's text is written on its sheet: the middle of it, and how far it is indented. */
    function lineAt(item, n, f) {
      const i = Math.max(0, item.lines.findIndex(l => l.n === n)), text = item.lines[i].t;
      return { y: item.y + ((item.again ? 1 : 0) + i + 0.5) * CODE_LH * f, indent: text.length - text.trimStart().length };
    }

    // ---- the view

    function readColors() {
      const style = getComputedStyle(canvas);
      for (const name of ['desk', 'ink', 'ink-soft', 'halo', 'page-ink', 'mark', 'wash', 'wash-strong', 'pen',
                          'sheet', 'sheet-ink', 'sheet-soft', 'sheet-kw', 'sheet-lit'])
        colors[name] = style.getPropertyValue('--' + name).trim() || '#888';
      dim = parseFloat(style.getPropertyValue('--page-dim')) || 1;
    }

    plane.pad = () => vw < 560 ? { l: 28, r: 10, t: 54, b: 14 } : { l: 44, r: 24, t: 22, b: 22 };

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
    function zoomed(f) {
      const k = Math.min(maxK(), Math.max(minK(), cam.k * f));
      const cx = cam.x + vw / 2 / cam.k, cy = cam.y + vh / 2 / cam.k;
      return { k, x: cx - vw / 2 / k, y: cy - vh / 2 / k };
    }
    plane.zoomBy = f => goTo(zoomed(f));
    /** A page, with the sheet beside it, around a height on it. */
    function flyToPage(slot, y) {
      const pad = plane.pad(), w = spread(slot) + 60;
      const h = Math.min(PH + 40, w * (vh - pad.t - pad.b) / Math.max(200, vw - pad.l - pad.r));
      plane.flyTo({ x: xs[slot] - 30, y: ys[slot] + Math.max(-20, Math.min(PH + 20 - h, y - h / 2)), w, h }, 1);
    }
    plane.flyToPassage = p => flyToPage(p.slot, p.wash[0][2] + 80);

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
      settle = setTimeout(pump, 130);
    }

    const sx = x => (x - cam.x) * cam.k, sy = y => (y - cam.y) * cam.k;
    const isLit = p => lit.passages.has(p) || (lit.block >= 0 && p.blocks.includes(lit.block));

    function render() {
      const k = cam.k, w = PW * k, need = w * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.globalCompositeOperation = 'source-over';
      ctx.fillStyle = colors.desk;
      ctx.fillRect(0, 0, vw, vh);
      title(k);

      // the pages: from the PDF where they have been drawn, else the nearest picture
      let top = C.levels.findIndex(l => l.w >= need * 0.75);
      if (top < 0) top = C.levels.length - 1;
      const reading = pdfjs && need >= 380, width = READ.find(r => r >= need * 0.85) || READ[READ.length - 1];
      const wy0 = cam.y, wy1 = cam.y + vh / k, wx0 = cam.x, wx1 = cam.x + vw / k, cx = cam.x + vw / 2 / k, cy = cam.y + vh / 2 / k;
      const snap = w < 40 ? v => Math.round(v * dpr) / dpr : v => v;
      const marks = [], shown = [];
      wanted = [];
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = need < 256 ? 'high' : 'medium';
      ctx.globalAlpha = dim;
      for (const row of rows) {
        if (row.y + PH < wy0 || row.y > wy1) continue;
        const y = snap(sy(row.y)), h = Math.max(1 / dpr, snap(sy(row.y + PH)) - y);
        for (let s = row.from; s <= row.to; s++) {
          if (xs[s] + spread(s) < wx0 || xs[s] > wx1) continue;
          if (onPage.has(s)) marks.push(s);
          if (sheets.has(s)) shown.push(sheets.get(s));
          if (xs[s] + PW < wx0) continue;
          const x = snap(sx(xs[s])), pw = Math.max(1 / dpr, snap(sx(xs[s] + PW)) - x);
          const drawn = reading && read.get(s);
          if (drawn) { drawn.used = tick; ctx.drawImage(drawn.canvas, x, y, pw, h); }
          else drawPicture(s, top, x, y, pw, h);
          if (reading) wanted.push({ slot: s, w: width, d: Math.hypot(xs[s] + PW / 2 - cx, row.y + PH / 2 - cy) });
        }
      }
      ctx.globalAlpha = 1;
      wanted.sort((a, b) => a.d - b.d);

      // the passages that are encoded, in highlighter, once they can be made out
      ctx.globalCompositeOperation = 'multiply';
      for (const s of w < 46 ? [] : marks) {
        const x = sx(xs[s]), y = sy(ys[s]);
        const on = onPage.get(s);
        for (const { r, p } of on.wash) {
          ctx.fillStyle = isLit(p) ? colors['wash-strong'] : colors.wash;
          ctx.fillRect(x + r[1] * k, y + r[2] * k, r[3] * k, r[4] * k);
        }
        for (const { r, p, block } of on.phrase) {
          ctx.fillStyle = lit.passages.has(p) || lit.block === block ? colors.mark : colors['wash-strong'];
          ctx.fillRect(x + r[1] * k, y + r[2] * k, r[3] * k, r[4] * k);
        }
      }
      ctx.globalCompositeOperation = 'source-over';

      for (const sheet of shown) drawSheet(sheet, k, w);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      if (w >= 60) for (const sheet of shown) threads(sheet, k);
      labels(k, w);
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
      ctx.fillText(`${C.edition} · ${N.toLocaleString('en-US')} pages`.toUpperCase(), x, y + size * 0.62);
      if ('letterSpacing' in ctx) ctx.letterSpacing = '0px';
    }

    const INK = { kw: 'sheet-kw', label: 'sheet-ink', str: 'sheet-soft', com: 'sheet-soft', '': 'sheet-ink' };

    function drawSheet(sheet, k, w) {
      const f = sheet.f, FS = CODE_FS * f, LH = CODE_LH * f;
      const snap = w < 40 ? v => Math.round(v * dpr) / dpr : v => v;
      const x0 = snap(sx(sheet.x)), y0 = snap(sy(sheet.y)), fpx = FS * k;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.fillStyle = colors.sheet;                       // the same quiet blue however small it is
      ctx.fillRect(x0, y0, Math.max(1 / dpr, snap(sx(sheet.x + SHEET)) - x0), Math.max(1 / dpr, snap(sy(sheet.y + PH)) - y0));
      if (w < 14) return;
      ctx.fillStyle = colors.pen; ctx.fillRect(x0, y0, 4 * k, PH * k);
      ctx.setTransform(k * dpr, 0, 0, k * dpr, x0 * dpr, y0 * dpr);
      ctx.textBaseline = 'alphabetic'; ctx.textAlign = 'left';
      const cw = measure('code', 'M') * f;
      const face = { kw: `600 ${FS}px ${MONO}`, label: `600 ${FS}px ${MONO}`, com: `italic 400 ${FS}px ${MONO}`, '': `400 ${FS}px ${MONO}` };
      if (fpx >= 4.5) {
        ctx.font = `400 9.5px ${MONO}`; ctx.fillStyle = colors['sheet-soft'];
        ctx.fillText(sheet.blocks[0].block.file.path, CODE_L, 62);
        ctx.textAlign = 'right'; ctx.fillText('beside page ' + (sheet.slot + 1), SHEET - CODE_R, 62); ctx.textAlign = 'left';
      }
      for (const s of sheet.blocks) {
        const on = s.block.id === lit.block;
        const told = new Set(s.block.links.filter(l => lit.passages.has(l.passage)).map(l => l.line));
        let y = s.y + LH * 0.78;
        ctx.fillStyle = colors['sheet-lit'];
        if (on) ctx.fillRect(CODE_L - 12, s.y - 5, SHEET - CODE_L - CODE_R + 24, s.h + 10);
        const faint = s.again && !on && !told.size ? 0.6 : 1;
        if (s.again) {
          if (fpx >= 3.4) { ctx.globalAlpha = faint; ctx.font = `italic 400 ${FS * 0.8}px ${SERIF}`; ctx.fillStyle = colors['sheet-soft'];
                            ctx.fillText('shown again from the sheet beside page ' + (s.block.home + 1), CODE_L, y); }
          y += LH;
        }
        for (const line of s.lines) {
          if (!on && told.has(line.n)) {
            ctx.globalAlpha = 1; ctx.fillStyle = colors['sheet-lit'];
            ctx.fillRect(CODE_L - 12, y - LH * 0.78, SHEET - CODE_L - CODE_R + 24, LH);
          }
          if (fpx < 3.4) {                                 // too small to read: a bar for each line
            const indent = line.t.length - line.t.trimStart().length;
            ctx.fillStyle = line.first ? colors['sheet-kw'] : colors['sheet-ink'];
            ctx.globalAlpha = faint * (line.first ? 0.9 : 0.45);
            ctx.fillRect(CODE_L + indent * cw, y - FS * 0.62, (line.t.length - indent) * cw, FS * 0.5);
          } else {
            ctx.globalAlpha = faint;
            let x = CODE_L;
            for (const tok of tokens(line.t, line.first)) {
              if (tok.t.trim()) {
                ctx.font = face[tok.k] || face[''];
                ctx.fillStyle = colors[INK[tok.k]];
                ctx.fillText(tok.t, x, y);
              }
              x += tok.t.length * cw;
            }
          }
          y += LH;
        }
        ctx.globalAlpha = 1;
      }
    }

    /** A thread from each cited passage on the page to the line of the sheet that cites it. */
    function threads(sheet, k) {
      const x0 = xs[sheet.slot], y0 = ys[sheet.slot], cw = measure('code', 'M') * sheet.f;
      for (const item of sheet.blocks) {
        for (const link of item.block.links) {
          const p = link.passage;
          if (p.slot !== sheet.slot) continue;
          const r = (link.phrase || p.wash)[0], at = lineAt(item, link.line, sheet.f);
          const x1 = sx(x0 + r[1] + r[3] + 3), y1 = sy(y0 + r[2] + r[4] / 2);
          const x2 = sx(sheet.x + CODE_L + at.indent * cw - 7), y2 = sy(sheet.y + at.y - CODE_LH * sheet.f * 0.12);
          const dx = Math.max(20, (x2 - x1) * 0.45), on = lit.passages.has(p) || lit.block === item.block.id;
          ctx.strokeStyle = colors.pen; ctx.globalAlpha = on ? 1 : 0.36; ctx.lineWidth = on ? 1.8 : 1;
          ctx.beginPath(); ctx.moveTo(x1, y1); ctx.bezierCurveTo(x1 + dx, y1, x2 - dx, y2, x2, y2); ctx.stroke();
          ctx.fillStyle = colors.pen; ctx.beginPath(); ctx.arc(x1, y1, on ? 2.6 : 2, 0, 7); ctx.fill();
          ctx.globalAlpha = 1;
        }
      }
    }

    function fade(v, a, b) { return Math.max(0, Math.min(1, (v - a) / (b - a))); }

    function labels(k, w) {
      const pitch = (PH + GY) * k;
      ctx.textBaseline = 'middle';
      // the names of the subtitles, written across them while the pages are small
      const far = 1 - fade(w, 17, 30);
      if (far > 0) for (const g of groups) {
        if (!g.sub) continue;
        const y0 = sy(g.y0), y1 = sy(g.y1), h = y1 - y0, name = g.name.toUpperCase();
        if (g.rows >= 4) {
          const size = Math.max(11, Math.min(30, h * 0.11, (W * k) / (name.length * 0.95)));
          if (h < size * 2.2) continue;
          ctx.font = `600 ${size}px ${SANS}`;
          if ('letterSpacing' in ctx) {
            ctx.letterSpacing = (size * 0.2) + 'px';
            if (ctx.measureText(name).width > W * k - 10) ctx.letterSpacing = '0px';
          }
          if (ctx.measureText(name).width <= W * k - 6) {
            ctx.textAlign = 'center';
            ctx.globalAlpha = far;
            ctx.lineJoin = 'round'; ctx.lineWidth = Math.max(3, size * 0.3); ctx.strokeStyle = colors.halo;
            ctx.strokeText(name, sx(W / 2), (y0 + y1) / 2);
            ctx.fillStyle = colors['page-ink']; ctx.fillText(name, sx(W / 2), (y0 + y1) / 2);
          }
          if ('letterSpacing' in ctx) ctx.letterSpacing = '0px';
        } else if (pitch >= 9) {
          const x = sx(g.lastX) + 10, y = sy(g.y1 - PH / 2);
          ctx.font = `500 ${Math.max(10, Math.min(12, pitch * 0.9))}px ${SANS}`;
          ctx.textAlign = 'left';
          ctx.globalAlpha = far;
          if (ctx.measureText(g.name).width <= sx(W) - x) { ctx.fillStyle = colors.ink; ctx.fillText(g.name, x, y); }
        }
        ctx.globalAlpha = 1;
      }
      // a thumb tab for each subtitle, at the left of its first row, staying in view while the subtitle is
      const tab = Math.max(11, Math.min(20, pitch - 1.5));
      ctx.textAlign = 'center';
      for (const g of groups) {
        if (!g.sub) continue;
        const top = sy(g.y0), bottom = sy(g.y1);
        if (bottom < tab + 6 || top > vh) continue;
        const y = Math.max(top, Math.min(8, bottom - tab));
        const x = Math.max(sx(0) - tab - 5, 5);
        ctx.fillStyle = colors.ink;
        ctx.beginPath();
        if (ctx.roundRect) ctx.roundRect(x, y, tab, tab, [tab * 0.28, 0, 0, tab * 0.28]); else ctx.rect(x, y, tab, tab);
        ctx.fill();
        ctx.fillStyle = colors.desk;
        ctx.font = `600 ${Math.round(tab * 0.62)}px ${SANS}`;
        ctx.fillText(g.sub, x + tab / 2, y + tab / 2 + 0.5);
      }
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

    function under(mx, my) {
      const wx = cam.x + mx / cam.k, wy = cam.y + my / cam.k;
      for (const row of rows) {
        if (wy < row.y || wy > row.y + PH) continue;
        for (let s = row.from; s <= row.to; s++) {
          if (wx < xs[s] || wx > xs[s] + spread(s)) continue;
          const lx = wx - xs[s], ly = wy - row.y;
          if (lx <= PW) {
            const on = onPage.get(s);
            if (on) for (const { r, p } of on.wash)
              if (lx >= r[1] && lx <= r[1] + r[3] && ly >= r[2] && ly <= r[2] + r[4]) return { slot: s, y: ly, passage: p };
            return { slot: s, y: ly };
          }
          const sheet = sheets.get(s);
          if (sheet && wx >= sheet.x) for (const item of sheet.blocks) {
            if (ly < item.y - 6 || ly > item.y + item.h + 6) continue;
            const i = Math.floor((ly - item.y) / (CODE_LH * sheet.f)) - (item.again ? 1 : 0);
            return { slot: s, y: ly, block: item.block, line: item.lines[i] ? item.lines[i].n : -1 };
          }
          return { slot: s, y: ly };
        }
      }
      return null;
    }

    /** Point at a passage and its lines light; at a line that cites and its passage does; elsewhere on a block, all of it. */
    function hover(u) {
      let block = -1, told = [];
      if (u && u.passage) told = [u.passage];
      else if (u && u.block) {
        told = u.block.links.filter(l => l.line === u.line).map(l => l.passage);
        if (!told.length) block = u.block.id;
      }
      if (block === lit.block && told.length === lit.passages.size && told.every(p => lit.passages.has(p))) return;
      lit.block = block; lit.passages = new Set(told);
      draw();
    }

    const pointers = new Map();
    let dragged = 0, pinch = 0;
    canvas.addEventListener('pointerdown', e => {
      canvas.setPointerCapture(e.pointerId);
      pointers.set(e.pointerId, { x: e.offsetX, y: e.offsetY });
      dragged = 0; anim = null;
      if (pointers.size === 2) { const [a, b] = [...pointers.values()]; pinch = Math.hypot(a.x - b.x, a.y - b.y); }
    });
    canvas.addEventListener('pointermove', e => {
      const p = pointers.get(e.pointerId);
      if (!p) {
        const u = PW * cam.k >= 110 ? under(e.offsetX, e.offsetY) : null;
        hover(u && (u.passage || u.block) ? u : null);
        canvas.style.cursor = u && (u.passage || u.block) ? 'pointer' : 'grab';
        return;
      }
      const dx = e.offsetX - p.x, dy = e.offsetY - p.y;
      p.x = e.offsetX; p.y = e.offsetY;
      dragged += Math.abs(dx) + Math.abs(dy);
      if (pointers.size === 2) {
        const [a, b] = [...pointers.values()], d = Math.hypot(a.x - b.x, a.y - b.y);
        if (pinch) zoomAt((a.x + b.x) / 2, (a.y + b.y) / 2, d / pinch);
        pinch = d;
        return;
      }
      cam.x -= dx / cam.k; cam.y -= dy / cam.k;
      clampView(); draw();
      canvas.style.cursor = 'grabbing';
    });
    const lift = e => {
      const was = pointers.size;
      pointers.delete(e.pointerId);
      pinch = 0;
      canvas.style.cursor = 'grab';
      if (was !== 1 || dragged >= 5 || e.type !== 'pointerup') return;
      const u = under(e.offsetX, e.offsetY);
      if (!u) return;
      if (u.passage) plane.flyToPassage(u.passage);
      else if (u.block) {
        const cited = u.block.links.find(l => l.line === u.line);
        plane.flyToPassage(cited ? cited.passage : u.block.passages.find(p => p.slot === u.slot) || u.block.passages[0]);
      } else if (PW * cam.k < 190) flyToPage(u.slot, u.y);          // a small page: come down to it
    };
    canvas.addEventListener('pointerup', lift);
    canvas.addEventListener('pointercancel', lift);
    canvas.addEventListener('pointerleave', () => hover(null));
    canvas.addEventListener('wheel', e => {
      e.preventDefault();
      const step = e.deltaMode === 1 ? 32 : 1;
      zoomAt(e.offsetX, e.offsetY, Math.exp(-e.deltaY * step * (e.ctrlKey ? 0.012 : 0.0022)));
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
      setSheets();
      atlas(C.levels[0], 0, true).pinned = true;   // every page, small: always something to show
      ready = true;
      resize();
    }

    new ResizeObserver(() => { if (ready) resize(); }).observe(canvas);
    const themed = () => { readColors(); draw(); };
    window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', themed);
    new MutationObserver(themed).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });

    const faces = Object.values(FONTS).concat([`600 12px ${SANS}`, `400 12px ${SANS}`, `600 40px ${SERIF}`, `400 40px ${SERIF}`]);
    const loaded = document.fonts && document.fonts.load
      ? Promise.all(faces.map(f => document.fonts.load(f).catch(() => null))) : Promise.resolve();
    Promise.race([loaded, new Promise(r => setTimeout(r, 2500))]).then(start);
    if (document.fonts) document.fonts.addEventListener('loadingdone', () => { if (ready) { setSheets(); draw(); } });

    return plane;
  }

  window.Plane = { create };
})();
