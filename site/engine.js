/* The interpreter, in the browser: Bracton compiled to WebAssembly, in a worker so the plane stays
   smooth, or, where a page may not start a worker, imported by the page itself.

   As a worker, it is sent { id, form } and answers { id, result } or { id, error }. Imported, its
   `answer(form)` gives the result. engine.wasm, built beside this file, is the interpreter;
   engine.json holds the text of the files it reads (the rules the form asks of, what was
   published that they rest on, and the project file that roots them), by path. */

const SAME = new URL(import.meta.url).search;           // the same version of each
let ready = null;

function fetched(name, how) {
  return fetch(new URL(name + SAME, import.meta.url)).then(r => {
    if (!r.ok) throw new Error(`${name}: ${r.status}`);
    return how(r);
  });
}

/* A fresh instance, with every file handed to it. */
export async function start(wasm, files) {
  const { instance } = await WebAssembly.instantiate(wasm, {});
  const x = instance.exports, encoder = new TextEncoder();
  const put = text => {
    const bytes = encoder.encode(text), at = x.alloc(bytes.length);
    new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
    return [at, bytes.length];
  };
  for (const [path, text] of Object.entries(files)) {
    const [p, pl] = put(path), [t, tl] = put(text);
    x.add_file(p, pl, t, tl);
    x.dealloc(p, pl); x.dealloc(t, tl);
  }
  const out = () => new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.out_ptr(), x.out_len()));
  return request => {
    const [at, len] = put(request);
    let code;
    try { code = x.ask(at, len); }
    catch (err) {                                        // a trap: what the interpreter said, if it did
      const said = out(), trap = new Error(said || String(err && err.message || err));
      trap.trapped = true;
      throw trap;
    } finally { try { x.dealloc(at, len); } catch (_) { /* gone with the trap */ } }
    if (code !== 0) throw new Error(out());
    return out();
  };
}

async function begin() {
  const [wasm, files] = await Promise.all([
    fetched('engine.wasm', r => r.arrayBuffer()),
    fetched('engine.json', r => r.json()),
  ]);
  return { ask: await start(wasm, files), wasm, files };
}

export async function answer(form) {
  ready = ready || begin().catch(err => { ready = null; throw err; });   // a later attempt starts over
  const engine = await ready;
  try {
    return JSON.parse(engine.ask(JSON.stringify(form)));
  } catch (err) {
    // after a trap the instance cannot be trusted: the next question starts a new one
    if (err.trapped) ready = start(engine.wasm, engine.files).then(ask => ({ ...engine, ask }));
    throw err;
  }
}

if (typeof WorkerGlobalScope !== 'undefined' && self instanceof WorkerGlobalScope)
  self.onmessage = async e => {
    const { id, form } = e.data;
    try { self.postMessage({ id, result: await answer(form) }); }
    catch (err) { self.postMessage({ id, error: String(err && err.message || err) }); }
  };
