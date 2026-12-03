/* The interpreter, in the browser: Python under Pyodide, in a worker so the plane stays smooth, or,
   where a page may not start a worker, imported by the page itself.

   As a worker, it is sent { id, form } and answers { id, result } or { id, error }. Imported, its
   `answer(form)` gives the result. Python and its standard library
   come from the CDN, once, and are cached; engine.json, built beside this file, holds the text of
   the interpreter, the rules and the form's own Python, by path. */
import { loadPyodide } from 'https://cdn.jsdelivr.net/npm/pyodide@314.0.8/pyodide.mjs';

const INDEX = 'https://cdn.jsdelivr.net/npm/pyodide@314.0.8/';
const HOME = '/home/pyodide/title26';
let ready = null;

async function start() {
  const [py, files] = await Promise.all([
    loadPyodide({ indexURL: INDEX }),
    fetch(new URL('engine.json' + new URL(import.meta.url).search, import.meta.url)).then(r => {   // the same version
      if (!r.ok) throw new Error(`engine.json: ${r.status}`);
      return r.json();
    }),
  ]);
  for (const [path, text] of Object.entries(files)) {
    const full = `${HOME}/${path}`;
    py.FS.mkdirTree(full.slice(0, full.lastIndexOf('/')));
    py.FS.writeFile(full, text);
  }
  py.runPython(`import sys\nsys.path.insert(0, ${JSON.stringify(HOME)})\nimport form`);
  return py.pyimport('form').ask;
}

export async function answer(form) {
  ready = ready || start().catch(err => { ready = null; throw err; });   // a later attempt starts over
  const ask = await ready;
  return JSON.parse(ask(JSON.stringify(form)));
}

if (typeof WorkerGlobalScope !== 'undefined' && self instanceof WorkerGlobalScope)
  self.onmessage = async e => {
    const { id, form } = e.data;
    try { self.postMessage({ id, result: await answer(form) }); }
    catch (err) { self.postMessage({ id, error: String(err && err.message || err) }); }
  };
