/* The search: what a query finds in the words of the title's pages and in the Bracton beside them.

   The words of the pages are in t00.txt, t01.txt and on (build.py writes them), CODE.text.per pages
   to a file, a page to a line: the sections its running head names, a tab, and its text. They are
   fetched the first time something is searched for, and kept. A query is read as a pattern that
   forgives what printing does to words: any case, a space or none between words (or the underscore
   that joins the words of a name in Bracton), a hyphen or none, and the code's two single quotes for
   a double one. */
(function () {
  'use strict';

  const C = window.CODE, T = C.text || { per: 1, files: 0, v: '' };
  const shelf = [];                             // i -> Promise<{ text, starts }>, a file of pages

  function file(i) {
    if (!shelf[i]) shelf[i] = fetch(`t${String(i).padStart(2, '0')}.txt?v=${T.v}`)
      .then(r => { if (!r.ok) throw new Error(`t${i}: ${r.status}`); return r.text(); })
      .then(text => {
        const starts = [0];                     // where each page's line begins
        for (let at = text.indexOf('\n'); at >= 0 && at < text.length - 1; at = text.indexOf('\n', at + 1)) starts.push(at + 1);
        return { text, starts };
      })
      .catch(err => { shelf[i] = null; throw err; });
    return shelf[i];
  }

  const DASH = '[-‐‑‒–—]', QUOTE = '[\'‘’]', QUOTES = '(?:"|“|”|‘‘|’’|\'\')';
  /** The pattern a query is read as, or null if it asks for nothing. */
  function pattern(query) {
    const q = query.trim();
    let source = '', needed = 0;
    for (const ch of q) {
      if (/\s/.test(ch)) { if (!source.endsWith('[ _]*')) source += '[ _]*'; continue; }
      if (/[-‐-—]/.test(ch)) { source += DASH + '?'; continue; }
      needed++;
      if (/['‘’]/.test(ch)) source += QUOTE;
      else if (/["“”]/.test(ch)) source += QUOTES;
      else source += ch.replace(/[\\^$.*+?()[\]{}|/]/g, '\\$&');
    }
    return needed ? new RegExp(source, 'giu') : null;
  }

  /** A query that names a section, "32", "§ 45AA" or "section 25A", as the heading it is printed
      under: "§ 32. ". */
  function sectionOf(query) {
    const m = /^\s*(?:§+|sec(?:tion|\.)?)?\s*(\d+[A-Za-z]{0,3}(?:-\d+)?)\s*\.?\s*$/i.exec(query);
    return m ? new RegExp(`§ ?${m[1]}\\. (?=\\p{Lu})`, 'iu') : null;
  }

  /** Words around a place in a page's text: { before, hit, after }. */
  function around(line, a, z) {
    let from = Math.max(0, a - 70), to = Math.min(line.length, z + 110);
    if (from > 0) { const sp = line.indexOf(' ', from); if (sp >= 0 && sp < a) from = sp + 1; }
    if (to < line.length) { const sp = line.lastIndexOf(' ', to); if (sp > z) to = sp; }
    return { before: (from > 0 ? '…' : '') + line.slice(from, a), hit: line.slice(a, z), after: line.slice(z, to) + (to < line.length ? '…' : '') };
  }

  /** Search the pages for a pattern, a file at a time, in order. For each file as it is read,
      `found` is given its pages that have hits, [{ slot, head, count, near }], and how many files
      have been read. `heading`, if
      given, is a section heading to look for, and `section` is given where it is first printed:
      { slot, head, title, n }, n being which hit on its page the heading is, if the pattern finds it. Stops, and says nothing more, once `still()` is false. Each file is
      reported, with how many have been read, though nothing is found in it. */
  async function pages(re, found, still, heading, section) {
    const files = Array.from({ length: T.files }, (_, i) => i);
    const wanted = files.map(i => file(i).catch(() => null));        // ask for all at once
    let named = !heading;
    for (const i of files) {
      const f = await wanted[i];
      if (!still()) return;
      if (!f) continue;
      const out = [];
      let page = -1, last = null, end = 0;
      for (const m of f.text.matchAll(re)) {
        if (m.index >= end) {                   // the page this is on: they come in order
          while (page + 1 < f.starts.length && f.starts[page + 1] <= m.index) page++;
          end = page + 1 < f.starts.length ? f.starts[page + 1] : f.text.length;
        }
        if (!last || last.page !== page) {
          const line = f.text.slice(f.starts[page], end).replace(/\n$/, ''), tab = line.indexOf('\t');
          const at = m.index - f.starts[page];
          if (at <= tab) continue;              // the running head, not the page
          last = { page, slot: i * T.per + page, head: line.slice(0, tab), count: 0, near: around(line.slice(tab + 1), at - tab - 1, at - tab - 1 + m[0].length) };
          out.push(last);
        }
        last.count++;
      }
      if (!named) {
        const m = heading.exec(f.text);
        if (m) {
          named = true;
          let p = 0;
          while (p + 1 < f.starts.length && f.starts[p + 1] <= m.index) p++;
          const line = f.text.slice(f.starts[p], m.index + 200), tab = line.indexOf('\t'), at = m.index - f.starts[p];
          const before = [...line.matchAll(re)].filter(h => h.index > tab && h.index < at + m[0].length);
          const n = before.length && before[before.length - 1].index + before[before.length - 1][0].length > at ? before.length - 1 : null;
          const rest = f.text.slice(m.index + m[0].length, m.index + m[0].length + 140).split('\n')[0];
          const cut = /^(.{4,90}?)(?= \((?:a|1)\) |\.? \[|\. | [A-Z][a-z]+ [a-z]+ [a-z]+ |$)/.exec(rest);
          let title = cut ? cut[1] : rest.slice(0, 90);
          if (title.length >= 90 || !cut) title = title.slice(0, title.lastIndexOf(' ')) + '…';
          section({ slot: i * T.per + p, head: m[0].trim(), title, n });
        }
      }
      found(out, i + 1);
      await new Promise(r => setTimeout(r, 0));                       // let the page breathe between files
    }
  }

  window.Find = { pattern, sectionOf, pages, around, ready: () => T.files > 0 };
})();
