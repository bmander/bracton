/* The search: what a query finds in the words of the title's pages and in the Bracton beside them.

   The words of the pages are in t00.txt, t01.txt and on (site/builder writes them), CODE.text.per pages
   to a file, a page to a line: the sections its running head names, a tab, and its text. They are
   fetched the first time something is searched for, and kept. A query is read as a pattern that
   forgives what printing does to words: any case, a space or none between words (or the underscore
   that joins the words of a name in Bracton), a hyphen or none, and the code's two single quotes for
   a double one. */
(function () {
  'use strict';

  const C = window.CODE, T = C.text || { per: 1, files: 0, v: '' };
  const shelf = [];                             // i -> a promise of the file's pages, each [head, text]

  function file(i) {
    if (!shelf[i]) shelf[i] = fetch(`t${String(i).padStart(2, '0')}.txt?v=${T.v}`)
      .then(r => { if (!r.ok) throw new Error(`t${i}: ${r.status}`); return r.text(); })
      .then(text => text.replace(/\n$/, '').split('\n').map(line => line.split('\t')))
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

  /** A query that names a section, "32", "§ 45AA", "section 25A", "RCW 82A.04.030", or
      "KCC 4A.500.010", as the heading it is printed under. */
  function sectionOf(query) {
    const dotted = /^\s*(?:(?:rcw|k\.?c\.?c\.?)\s+|§+\s*|sec(?:tion|\.)?\s*)?(\d+[A-Za-z]?\.\d+[A-Za-z]?\.\d+[A-Za-z]?)\s*\.?\s*$/i.exec(query);
    if (dotted) {
      const num = dotted[1].replace(/\./g, '\\.');
      if (C.source === 'kcc') return new RegExp(`(?<!K\\.C\\.C\\. )(?<![\\d.])${num} (?=\\p{Lu}|")`, 'iu');
      return new RegExp(`RCW ${num} (?=\\p{Lu}|")`, 'iu');
    }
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

  /** A section's title, from the words after its heading: up to its first subsection, or the first
      sentence of its text. */
  function titleOf(rest) {
    const cut = /^(.{4,90}?)(?= \((?:a|1)\) |\.? \[|\. | [A-Z][a-z]+ [a-z]+ [a-z]+ |$)/.exec(rest.slice(0, 140));
    return cut ? cut[1] : rest.slice(0, rest.lastIndexOf(' ', 90)) + '…';
  }

  /** Search the pages for a pattern, a file at a time, in order. For each file as it is read,
      `found` is given its pages that have hits, [{ slot, head, count, near }], though there are none,
      and how many files have been read. `heading`, if given, is a section heading to look for, and
      `section` is given where it is first printed: { slot, head, title, n }, n being which hit on its
      page the heading is, if the pattern finds it. Stops, and says nothing more, once `still()` is
      false. A pattern finds nothing across a page, or in its head: it matches no newline or tab. */
  async function pages(re, found, still, heading, section) {
    const wanted = Array.from({ length: T.files }, (_, i) => file(i).catch(() => null));   // ask for all at once
    let named = !heading;
    for (let i = 0; i < wanted.length; i++) {
      const f = await wanted[i];
      if (!still()) return;
      if (!f) continue;
      const out = [];
      f.forEach(([head, text], p) => {
        const hits = [...text.matchAll(re)];
        if (hits.length) out.push({ slot: i * T.per + p, head, count: hits.length, near: around(text, hits[0].index, hits[0].index + hits[0][0].length) });
        const m = !named && heading.exec(text);
        if (!m) return;
        named = true;
        const n = hits.findLastIndex(h => h.index < m.index + m[0].length && h.index + h[0].length > m.index);
        section({ slot: i * T.per + p, head: m[0].trim(), title: titleOf(text.slice(m.index + m[0].length)), n: n < 0 ? null : n });
      });
      found(out, i + 1);
      await new Promise(r => setTimeout(r, 0));                       // let the page breathe between files
    }
  }

  window.Find = { pattern, sectionOf, pages, ready: () => T.files > 0 };
})();
