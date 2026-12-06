/* The interpreter, in the browser: Bracton compiled to WebAssembly, in a worker so the plane stays
   smooth, or, where a page may not start a worker, imported by the page itself.

   As a worker, it is sent { id, form } and answers { id, result } or { id, error }. Imported, its
   `answer(form)` gives the result. engine.wasm, built beside this file, is the interpreter;
   engine.json holds the text of the files it reads (the rules the form asks of, what was
   published that they rest on, and the project file that roots them), by path.

   Sent { warm: bytes } (imported, `warm(bytes, told)`), it starts on those now, before any form,
   and says how they come: { loading: { loaded, total } } as each piece arrives (total the bytes
   the page was told there are, 0 if it was not), then { loading: { ready: true } }, or
   { loading: { failed } }. Begun again after a failure, it says so again. */

const SAME = new URL(import.meta.url).search;           // the same version of each
let ready = null, total = 0, told = () => {};

/** The bytes of a file beside this one, each piece counted to `got` as it arrives. */
async function fetched(name, got) {
  const r = await fetch(new URL(name + SAME, import.meta.url));
  if (!r.ok) throw new Error(`${name}: ${r.status}`);
  if (!r.body) { const all = new Uint8Array(await r.arrayBuffer()); got(all.length); return all; }
  const reader = r.body.getReader(), pieces = [];
  let n = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    pieces.push(value); n += value.length; got(value.length);
  }
  const all = new Uint8Array(n);
  let at = 0;
  for (const p of pieces) { all.set(p, at); at += p.length; }
  return all;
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
  let loaded = 0;
  const got = n => { loaded += n; told({ loaded, total }); };
  try {
    const [wasm, json] = await Promise.all([fetched('engine.wasm', got), fetched('engine.json', got)]);
    const files = JSON.parse(new TextDecoder().decode(json));
    const engine = { ask: await start(wasm, files), wasm, files };
    told({ ready: true });
    return engine;
  } catch (err) {
    told({ failed: String(err && err.message || err) });
    throw err;
  }
}

/** The interpreter, begun once; a later attempt after a failure starts over. */
function begun() {
  return ready = ready || begin().catch(err => { ready = null; throw err; });
}

/** Begin on the interpreter now, `bytes` of it to fetch, telling `progress` how it comes. */
export function warm(bytes, progress) {
  total = bytes || 0;
  if (progress) told = progress;
  begun().catch(() => { /* told */ });
}

export async function answer(form) {
  const engine = await begun();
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
    if ('warm' in e.data) { warm(e.data.warm, loading => self.postMessage({ loading })); return; }
    const { id, form } = e.data;
    try { self.postMessage({ id, result: await answer(form) }); }
    catch (err) { self.postMessage({ id, error: String(err && err.message || err) }); }
  };
