//! Build the companion site: every official page of a title on one plane, with Bracton beside the
//! pages it encodes.
//!
//!     cargo run --release -p site-build                what changed since the last build
//!     cargo run --release -p site-build -- --images    the page images, PDFs and text too, from scratch
//!     cargo run --release -p site-build -- --check rules/title26/sec11.brac
//!                                                      each cite of those files against the printed
//!                                                      text, and nothing built
//!
//! Needs poppler's pdftoppm, pdftotext and pdftocairo, cwebp, curl, and the wasm32-unknown-unknown
//! target, for the interpreter the form runs on. What it fetches is kept in site/cache, and the
//! site is written to site/build: a static folder, as GitHub Pages serves one: the front page, the
//! README, at its top, the primer on the language, from primer.md, under primer/, and the edition
//! under irs/.
//!
//! The pictures do not depend on what is encoded: only data.js changes when a rule cites something new.
//!   a{W}_{N}.webp   pages W pixels wide, in reading order, many to a file, for when they are small
//!   c{N}.pdf        the official PDF, CHUNK pages to a file, which the browser draws when they are large
//!   t{N}.txt        the words of the pages, TEXT pages to a file, which the search reads

/// A regular expression, compiled the first time it is asked for.
macro_rules! re {
    ($pattern:expr) => {{
        static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        $crate::compiled(&R, $pattern)
    }};
}

fn compiled(cell: &'static std::sync::OnceLock<regex::Regex>, pattern: &str) -> &'static regex::Regex {
    cell.get_or_init(|| regex::Regex::new(pattern).unwrap())
}

mod cites;
mod landing;
mod markdown;
mod usc;

use image::{imageops, GrayImage};
use indexmap::{IndexMap, IndexSet};
use serde_json::{json, Map, Value as Json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use bracton::threads::parallel;

const POINTS: (f64, f64) = (612.0, 792.0); // a page of the official PDF
const WIDTHS: [u32; 5] = [16, 32, 64, 128, 256]; // the pictures of the pages, small to large
const ATLAS: u32 = 2048;
const CHUNK: usize = 16;
const TEXT: usize = 256;
const HEAD: f64 = 50.0; // the running head is above this, in points from the top

fn unit() -> f64 {
    850.0 / POINTS.0 // the page script draws a page 850 wide
}

fn fail(text: impl AsRef<str>) -> ! {
    eprintln!("{}", text.as_ref());
    std::process::exit(1)
}

struct Site {
    here: PathBuf,
    root: PathBuf,
    cache: PathBuf,
    top: PathBuf, // the site: its front page, and the edition under it
    out: PathBuf, // the edition: irs/
    title: Json,
    pages: usize,
    rules: IndexMap<String, Vec<String>>,
    notes: IndexMap<String, String>,
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| fail(format!("{}: {}", path.display(), e)))
}

fn write(path: &Path, text: impl AsRef<[u8]>) {
    std::fs::write(path, text).unwrap_or_else(|e| fail(format!("{}: {}", path.display(), e)));
}

fn run(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap_or_else(|e| fail(format!("{:?}: {}", cmd, e)));
    if !out.status.success() {
        fail(format!("{:?}: {}", cmd, String::from_utf8_lossy(&out.stderr)));
    }
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// Lower case letters and digits only.
fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

/// x rounded to one place, halves to even, as near as a float can be written.
fn round1(x: f64) -> f64 {
    format!("{:.1}", x).parse().unwrap()
}

impl Site {
    fn new() -> Site {
        let here = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let root = here.parent().unwrap().to_path_buf();
        let title: Json = serde_json::from_str(&read(&here.join("title26.json"))).unwrap();
        let encoded: Json = serde_json::from_str(&read(&here.join("encoded.json"))).unwrap();
        let rules = encoded["rules"].as_object().unwrap().iter()
            .map(|(k, v)| (k.clone(), v.as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect()))
            .collect();
        let notes = encoded["notes"].as_object().unwrap().iter()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
        Site {
            cache: here.join("cache"), top: here.join("build"), out: here.join("build").join("irs"), pages: title["pages"].as_u64().unwrap() as usize,
            here, root, title, rules, notes,
        }
    }

    fn shelf(&self) -> Vec<String> {
        (0..self.pages.div_ceil(TEXT)).map(|i| format!("t{:02}.txt", i)).collect()
    }

    /// A file from the publisher, kept from one build to the next.
    fn fetched(&self, name: &str, url: &str) -> PathBuf {
        std::fs::create_dir_all(&self.cache).unwrap();
        let path = self.cache.join(name);
        if path.exists() {
            return path;
        }
        println!("fetching {}", url);
        // govinfo answers for a file it has not with a page of its own, sent from /error
        let part = self.cache.join(format!("{}.part", name));
        for wait in [0u64, 5, 20, 60] {
            std::thread::sleep(std::time::Duration::from_secs(wait));
            let out = Command::new("curl").args(["-fsSL", "--retry", "3", "-A", "bracton-site-build", "-w", "%{url_effective}", "-o"])
                .arg(&part).arg(url).output();
            match out {
                Ok(o) if o.status.success() => {
                    let last = String::from_utf8_lossy(&o.stdout).to_string();
                    let path_part = last.split("://").nth(1).and_then(|r| r.find('/').map(|i| r[i..].to_string())).unwrap_or_default();
                    let path_part = path_part.split(['?', '#']).next().unwrap_or("").trim_end_matches('/').to_string();
                    if path_part == "/error" {
                        fail(format!("the publisher has no {}", url));
                    }
                    std::fs::rename(&part, &path).unwrap(); // whole or not at all, so a failed fetch is not kept
                    return path;
                }
                Ok(o) => println!("  {}", String::from_utf8_lossy(&o.stderr).trim()),
                Err(e) => println!("  {}", e),
            }
        }
        fail(format!("could not fetch {}", url))
    }

    fn text_url(&self, chapter: &str) -> String {
        self.title["text"].as_str().unwrap().replace("{}", chapter)
    }
}

// ---- where each cited passage is printed

/// A run of pages as one string of letters and digits, each knowing the word it came from.
struct Printed {
    words: Vec<(usize, f64, f64, f64, f64)>,
    owner: Vec<usize>,
    text: String,
}

type Run = (usize, usize);

impl Printed {
    fn new(pdf: &Path, first: usize, last: usize) -> Printed {
        let xml = run(Command::new("pdftotext").args(["-bbox", "-f", &first.to_string(), "-l", &last.to_string()]).arg(pdf).arg("-"));
        let word = re!(r#"<page |<word xMin="[\d.]+" yMin="[\d.]+" xMax="[\d.]+" yMax="[\d.]+">.*?</word>"#);
        let (mut words, mut owner, mut text) = (vec![], vec![], String::new());
        let mut page = first - 1;
        for m in word.find_iter(&xml).map(|m| m.as_str()) {
            if m == "<page " {
                page += 1;
                continue;
            }
            // <word xMin="x0" yMin="y0" xMax="x1" yMax="y1">the word</word>, as the pattern has it
            let parts: Vec<&str> = m.splitn(9, '"').collect();
            let f = |i: usize| parts[i].parse::<f64>().unwrap();
            let y1 = f(7);
            if y1 > HEAD {
                // below the running head
                let said = &parts[8][1..parts[8].len() - "</word>".len()];
                let n = if said.contains('&') {
                    norm(&said.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\""))
                } else {
                    norm(said)
                };
                owner.extend(std::iter::repeat_n(words.len(), n.len()));
                text += &n;
                words.push((page, f(1), f(3), f(5), y1));
            }
        }
        Printed { words, owner, text }
    }

    fn find_from(&self, n: &str, start: usize) -> Option<usize> {
        if start > self.text.len() {
            return None;
        }
        self.text[start..].find(n).map(|i| i + start)
    }

    fn find(&self, text: &str, start: usize) -> Option<Run> {
        let n = norm(text);
        self.find_from(&n, start).map(|at| (at, at + n.len()))
    }

    /// Where a note says some words. A place written PL103-66.13201(d) is section 13201(d) of Pub.
    /// L. 103-66: the words are those nearest after the note that names it, by as much of the
    /// provision as the note's heading gives. With the punctuation gone, the section's number
    /// follows the law's at once ("Pub. L. 115-97, § 13001(a)") or after a word ("title XIII, §
    /// 13201(d)").
    fn noted(&self, place: &str, words: &str) -> Option<Run> {
        let n = norm(words);
        let hits: Vec<usize> = if n.is_empty() { vec![] } else { self.text.match_indices(&n).map(|(i, _)| i).collect() };
        let law = re!(r"^PL(\d+)-(\d+)\.(\d+)((?:\([^)]+\))*)$").captures(place);
        let (Some(law), false) = (law, hits.is_empty()) else {
            return hits.first().map(|&h| (h, h + n.len()));
        };
        let parts: Vec<&str> = re!(r"\(([^)]+)\)").captures_iter(&law[4]).map(|c| c.get(1).unwrap().as_str()).collect();
        for keep in (0..=parts.len()).rev() {
            let pattern = format!("publ{}{}(?:[a-z0-9]{{0,60}}?[a-z])?{}{}(?![0-9])", &law[1], &law[2], &law[3], parts[..keep].concat());
            let re = fancy_regex::Regex::new(&pattern).unwrap();
            // where each naming ends, in order
            let named: Vec<usize> = re.find_iter(&self.text).filter_map(|m| m.ok()).map(|m| m.end()).collect();
            // the hit nearest after a naming: the earliest of those as near
            let near = hits.iter().filter_map(|&h| {
                let before = named.partition_point(|&a| a <= h);
                before.checked_sub(1).map(|i| (h - named[i], h))
            }).min();
            if let Some((_, at)) = near {
                return Some((at, at + n.len()));
            }
        }
        None
    }

    /// Where a paragraph is printed, as runs of letters: one run, or several where a footnote, a
    /// column or a page comes between its parts. None if less than nine tenths of it is found.
    fn aligned(&self, text: &str, start: usize) -> Option<Vec<Run>> {
        let n = norm(text);
        if let Some(whole) = self.find_from(&n, start) {
            return Some(vec![(whole, whole + n.len())]);
        }
        let (nb, tb) = (n.as_bytes(), self.text.as_bytes());
        let (mut runs, mut at, mut found) = (vec![], 0usize, 0usize);
        while at < n.len() {
            let seed = &n[at..(at + 24).min(n.len())];
            let hit = self.find_from(seed, start).or_else(|| self.text.find(seed));
            let Some(hit) = hit.filter(|_| seed.len() >= 8) else {
                at += 1;
                continue;
            };
            let mut size = seed.len();
            while at + size < n.len() && hit + size < tb.len() && tb[hit + size] == nb[at + size] {
                size += 1;
            }
            runs.push((hit, hit + size));
            at += size;
            found += size;
        }
        if found as f64 >= 0.9 * n.len() as f64 { Some(runs) } else { None }
    }

    /// Where the paragraph at that place in a section is printed. A short one, or one the section
    /// says twice, is known by what is printed before and after it.
    fn placed(&self, paras: &[Json], at: usize, start: usize) -> Option<Vec<Run>> {
        let t = |i: usize| paras[i]["t"].as_str().unwrap();
        let n = norm(t(at));
        let before = if at > 0 { norm(t(at - 1)) } else { String::new() };
        let after = if at + 1 < paras.len() { norm(t(at + 1)) } else { String::new() };
        for (lead, tail) in [(&before, &after), (&String::new(), &after), (&before, &String::new())] {
            if !lead.is_empty() || !tail.is_empty() {
                if let Some(hit) = self.find_from(&format!("{}{}{}", lead, n, tail), start) {
                    return Some(vec![(hit + lead.len(), hit + lead.len() + n.len())]);
                }
            }
        }
        if n.len() >= 30 { self.aligned(t(at), start) } else { None }
    }

    /// A rectangle for each printed line of the words holding letters a..z: [page - 1, x, y, w, h].
    fn rects(&self, (a, z): Run) -> Vec<Json> {
        let mut lines: Vec<(usize, f64, f64, f64, f64)> = vec![];
        for i in self.owner[a]..=self.owner[z - 1] {
            let (page, x0, y0, x1, y1) = self.words[i];
            match lines.last_mut() {
                Some(last) if last.0 == page && (last.2 - y0).abs() < 3.0 && x0 >= last.3 - 1.0 => {
                    last.3 = x1;
                    last.4 = last.4.max(y1);
                    last.2 = last.2.min(y0);
                }
                _ => lines.push((page, x0, y0, x1, y1)),
            }
        }
        let u = unit();
        lines.into_iter().map(|(p, x0, y0, x1, y1)| json!([p - 1, round1((x0 - 1.5) * u), round1((y0 - 1.2) * u),
            round1((x1 - x0 + 3.0) * u), round1((y1 - y0 + 2.4) * u)])).collect()
    }
}

struct Passage {
    sec: String,
    cite: String,
    runs: Vec<Run>,
    head: usize,
    wash: Vec<Json>,
}

struct Link {
    passage: usize, // which, of the passages in order
    line: usize,
    phrase: Option<Vec<Json>>,
}

/// A file, and the links of each of its blocks.
type Linked = (cites::File, Vec<Vec<Link>>);

/// The files' blocks, and the passages they cite with where each is printed. Stops at a cite the
/// printed text does not bear out.
fn located(site: &Site, pdf: &Path) -> (Vec<Linked>, Vec<Json>) {
    let files: Vec<cites::File> = parallel(&site.rules.keys().collect::<Vec<_>>(), |f| cites::cited(&site.root, &site.root.join(f)))
        .into_iter().map(|f| f.unwrap_or_else(|e| fail(e))).collect();
    // each chapter read once, in the order of the last time a file names it, so that a section
    // in two is as the last read has it
    let mut chapters: IndexSet<&String> = IndexSet::new();
    for chapter in site.rules.values().flatten() {
        chapters.shift_remove(chapter);
        chapters.insert(chapter);
    }
    let pages: Vec<PathBuf> = chapters.iter().map(|c| site.fetched(&format!("{}.htm", c), &site.text_url(c))).collect();
    let mut text: BTreeMap<String, Json> = BTreeMap::new();
    for sections in parallel(&pages, |page| usc::sections(&read(page))) {
        text.extend(sections);
    }
    let mut starts: Vec<usize> = text.values().map(|s| s["page"].as_u64().unwrap() as usize).collect();
    starts.sort();
    let place_re = re!(r"^(\d+[A-Z]*)((?:\([^)]+\))*)$");
    // the section a cite is under: its own, or, for a provision set out as a note, the file's
    let section = |path: &str, place: &str| -> Option<String> {
        match place_re.captures(place) {
            Some(m) if text.contains_key(&m[1]) => Some(m[1].to_string()),
            _ => site.notes.get(path).cloned(),
        }
    };
    // the pages of each section cited, read all at once
    let cited: IndexSet<String> = files.iter()
        .flat_map(|f| f.blocks.iter().flat_map(|b| &b.cites).filter_map(|c| section(&f.path, &c.place)))
        .filter(|number| text.contains_key(number)).collect();
    let cited: Vec<String> = cited.into_iter().collect();
    let read = parallel(&cited, |number| {
        let page = text[number]["page"].as_u64().unwrap() as usize;
        let after = starts.iter().find(|&&s| s > page).copied().unwrap_or(site.pages);
        Printed::new(pdf, page, (after + 1).min(page + 40).min(site.pages))
    });
    let printed: BTreeMap<String, Printed> = cited.into_iter().zip(read).collect();
    let mut found: IndexMap<String, Passage> = IndexMap::new();
    let mut out = vec![];
    for f in files {
        let mut all_links = vec![];
        for block in &f.blocks {
            let mut links = vec![];
            for cite in &block.cites {
                let (place, words) = (cite.place.as_str(), cite.words.as_str());
                let at_where = format!("{}:{}: cites {}", f.path, block.line + cite.line, place);
                let m = place_re.captures(place);
                let in_text = m.as_ref().map(|m| text.contains_key(&m[1])).unwrap_or(false);
                let number = if in_text { m.as_ref().unwrap()[1].to_string() } else {
                    site.notes.get(&f.path).cloned()
                        .unwrap_or_else(|| fail(format!("{}: not a subsection of a section whose text was fetched", at_where)))
                };
                let sec = &text[&number];
                let p = &printed[&number];
                if !in_text {
                    // a provision set out as a note under the section
                    let hit = if words.is_empty() { None } else { p.noted(place, words) };
                    let Some(hit) = hit else {
                        fail(format!("{}: the notes under section {} do not say \"{}\"", at_where, number, words))
                    };
                    let key = format!("{}\u{0}{}\u{0}{:?}", number, place, hit);
                    let wash = p.rects(hit);
                    let (passage, _) = found.insert_full(key, Passage { sec: number.clone(), cite: place.to_string(), runs: vec![hit],
                                                                         head: 0, wash: wash.clone() });
                    links.push(Link { passage, line: cite.line, phrase: Some(wash) });
                    continue;
                }
                let path = m.as_ref().unwrap()[2].to_string();
                let key = format!("{}\u{0}{}", number, path);
                let passage = match found.get_index_of(&key) {
                    Some(i) => i,
                    None => {
                        let paras = sec["paras"].as_array().unwrap();
                        let Some(at) = paras.iter().position(|x| x["c"] == path.as_str() && x["h"] == 0) else {
                            fail(format!("{}: section {} has no {}", at_where, number, path))
                        };
                        let title: String = sec["title"].as_str().unwrap().chars().take(30).collect();
                        let head = p.find(&format!("{} {}", number, title), 0).unwrap_or((0, 0));
                        let Some(runs) = p.placed(paras, at, head.1) else {
                            fail(format!("{}: not printed as the text has it", at_where))
                        };
                        let wash = runs.iter().flat_map(|&r| p.rects(r)).collect();
                        found.insert_full(key, Passage { sec: number.clone(), cite: path, runs, head: head.1, wash }).0
                    }
                };
                let mut link = Link { passage, line: cite.line, phrase: None };
                if !words.is_empty() {
                    let passage = &found[passage];
                    let n = norm(words);
                    let hit = passage.runs.iter()
                        .find_map(|&(a, z)| p.text[a..z].find(&n).map(|at| (a + at, a + at + n.len())))
                        // words set apart from the paragraph they belong to, as a table under it is:
                        // the next place they are printed after it, or else the first in the section
                        .or_else(|| p.find(&n, passage.runs.last().unwrap().1))
                        .or_else(|| p.find(&n, passage.head))
                        .or_else(|| p.find(&n, 0));
                    let Some(hit) = hit else {
                        fail(format!("{}: section {} does not say \"{}\"", at_where, number, words))
                    };
                    link.phrase = Some(p.rects(hit));
                }
                links.push(link);
            }
            all_links.push(links);
        }
        out.push((f, all_links));
    }
    // the passages in the order they are printed: by page, column, and how far down
    let first_rect = |p: &Passage| -> (i64, bool, f64) {
        let w = p.wash[0].as_array().unwrap();
        (w[0].as_i64().unwrap(), w[1].as_f64().unwrap() > 425.0, w[2].as_f64().unwrap())
    };
    let mut order: Vec<usize> = (0..found.len()).collect();
    order.sort_by(|&a, &b| first_rect(&found[a]).partial_cmp(&first_rect(&found[b])).unwrap());
    let mut rank = vec![0; order.len()];
    for (i, &k) in order.iter().enumerate() {
        rank[k] = i;
    }
    for (_, links) in &mut out {
        for l in links.iter_mut().flatten() {
            l.passage = rank[l.passage];
        }
    }
    let passages = order.iter().map(|&k| {
        let p = &found[k];
        json!({"sec": p.sec, "cite": p.cite, "wash": p.wash})
    }).collect();
    (out, passages)
}

/// The files as the page has them: each block, with its links to the passages it cites.
fn files_json(files: &[Linked]) -> Json {
    Json::Array(files.iter().map(|(f, links)| {
        let blocks: Vec<Json> = f.blocks.iter().zip(links).map(|(b, ls)| {
            let links: Vec<Json> = ls.iter().map(|l| {
                let mut m = Map::new();
                m.insert("p".into(), json!(l.passage));
                m.insert("line".into(), json!(l.line));
                if let Some(phrase) = &l.phrase {
                    m.insert("phrase".into(), json!(phrase));
                }
                Json::Object(m)
            }).collect();
            let mut block = json!({"line": b.line, "code": b.code, "links": links});
            if let Some(t) = &b.todo {
                block["todo"] = if t.place.is_empty() { json!(t.kind) } else { json!([t.kind, t.place]) };
            }
            block
        }).collect();
        json!({"path": f.path, "about": f.about, "blocks": blocks})
    }).collect())
}

// ---- the pictures

struct Level {
    w: u32,
    h: u32,
    cols: u32,
    per: usize,
}

fn levels() -> Vec<Level> {
    WIDTHS.iter().map(|&w| {
        let h = (w as f64 * POINTS.1 / POINTS.0).round() as u32;
        let cols = ATLAS / w;
        let rows = if w == 256 { 3 } else { ATLAS / h }; // the largest in short strips: few pages are seen at once
        Level { w, h, cols, per: (cols * rows) as usize }
    }).collect()
}

fn levels_json() -> Json {
    Json::Array(levels().iter().map(|l| json!({"w": l.w, "h": l.h, "cols": l.cols, "per": l.per})).collect())
}

/// A grey image as WebP, by way of cwebp.
fn save_webp(sheet: &GrayImage, path: &Path) {
    let pgm = path.with_extension("pgm");
    let mut bytes = format!("P5\n{} {}\n255\n", sheet.width(), sheet.height()).into_bytes();
    bytes.extend_from_slice(sheet.as_raw());
    write(&pgm, bytes);
    run(Command::new("cwebp").args(["-quiet", "-q", "52", "-m", "4"]).arg(&pgm).arg("-o").arg(path));
    let _ = std::fs::remove_file(&pgm);
}

/// Every page at each width, in reading order, many to a file.
fn pictures(site: &Site, pdf: &Path) {
    let spec = levels();
    let n = site.pages;
    let mut sheets: Vec<Option<GrayImage>> = spec.iter().map(|_| None).collect();
    let big = (512u32, (512.0 * POINTS.1 / POINTS.0).round() as u32);
    // pages first..=last at each width
    let drawn = |&(first, last): &(usize, usize)| -> Vec<Vec<GrayImage>> {
        let mut child = Command::new("pdftoppm")
            .args(["-gray", "-scale-to-x", &big.0.to_string(), "-scale-to-y", &big.1.to_string(),
                   "-f", &first.to_string(), "-l", &last.to_string()]).arg(pdf)
            .stdout(Stdio::piped()).spawn().unwrap_or_else(|e| fail(format!("pdftoppm: {}", e)));
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let pages = (first..=last).map(|_| {
            let mut line = String::new();
            out.read_line(&mut line).unwrap();
            assert_eq!(line.trim(), "P5", "not a grey image");
            line.clear();
            out.read_line(&mut line).unwrap();
            let dims: Vec<u32> = line.split_whitespace().map(|x| x.parse().unwrap()).collect();
            line.clear();
            out.read_line(&mut line).unwrap();
            let mut raw = vec![0u8; (dims[0] * dims[1]) as usize];
            out.read_exact(&mut raw).unwrap();
            let image = GrayImage::from_raw(dims[0], dims[1], raw).unwrap();
            spec.iter().map(|s| imageops::resize(&image, s.w, s.h, imageops::FilterType::Lanczos3)).collect()
        }).collect();
        let _ = child.wait();
        pages
    };
    let runs: Vec<(usize, usize)> = (1..=n).step_by(200).map(|first| (first, n.min(first + 199))).collect();
    // as many runs at once as there are processors, then the sheets they fill saved at once
    for group in runs.chunks(threads()) {
        let mut full = vec![];
        for (&(first, last), pages) in group.iter().zip(parallel(group, drawn)) {
            for (page, smalls) in (first..=last).zip(pages) {
                let slot = page - 1;
                for ((level, s), small) in spec.iter().enumerate().zip(smalls) {
                    let cell = slot % s.per;
                    if cell == 0 {
                        let rows = s.per.min(n - slot).div_ceil(s.cols as usize) as u32;
                        sheets[level] = Some(GrayImage::from_pixel(s.cols * s.w, rows * s.h, image::Luma([255])));
                    }
                    let sheet = sheets[level].as_mut().unwrap();
                    let (x, y) = ((cell as u32 % s.cols) * s.w, (cell as u32 / s.cols) * s.h);
                    imageops::replace(sheet, &small, x as i64, y as i64);
                    if cell == s.per - 1 || slot == n - 1 {
                        full.push((sheets[level].take().unwrap(), site.out.join(format!("a{}_{}.webp", s.w, slot / s.per))));
                    }
                }
            }
        }
        parallel(&full, |(sheet, path)| save_webp(sheet, path));
        for &(_, last) in group {
            println!("pictures through page {}", last);
        }
    }
}

/// The official PDF, a few pages to a file, for the browser to draw from.
fn chunks(site: &Site, pdf: &Path) {
    let n = site.pages;
    let firsts: Vec<usize> = (1..=n).step_by(CHUNK).collect();
    parallel(&firsts, |&first| {
        let last = n.min(first + CHUNK - 1);
        run(Command::new("pdftocairo").args(["-pdf", "-f", &first.to_string(), "-l", &last.to_string()]).arg(pdf)
            .arg(site.out.join(format!("c{:03}.pdf", (first - 1) / CHUNK))));
        if ((first - 1) / CHUNK).is_multiple_of(40) {
            println!("PDF through page {}", last);
        }
    });
}

/// The words of every page, for the search: a page to a line, the sections its running head
/// names, a tab, and the text under the head, as poppler reads it (a word broken over two lines
/// made whole again), with the dots that lead across a table to a number made one, and the
/// printer's quotes and dashes made plain.
fn texts(site: &Site, pdf: &Path) {
    let band = |top: f64, height: f64| {
        let pdf = pdf.to_path_buf();
        let n = site.pages;
        std::thread::spawn(move || {
            let text = run(Command::new("pdftotext").args(["-x", "0", "-y", &top.to_string(), "-W", &POINTS.0.to_string(),
                "-H", &height.to_string()]).arg(&pdf).arg("-"));
            text.split('\u{c}').take(n).map(|s| s.to_string()).collect::<Vec<String>>()
        })
    };
    // the head and the body, read at once
    let (heads, bodies) = (band(0.0, HEAD), band(HEAD, POINTS.1 - HEAD));
    let (heads, bodies) = (heads.join().unwrap(), bodies.join().unwrap());
    let sections = re!(r"(§+)\s*");
    let dots = re!(r"\.{3,}(?: ?\.)*");
    let space = re!(r"\s+");
    let quotes = re!("\u{2018}\u{2018}|\u{2019}\u{2019}");
    let mut lines = vec![];
    for (head, body) in heads.iter().zip(&bodies) {
        let head: Vec<&str> = head.split('\n').filter(|w| w.contains('§')).collect();
        let head = sections.replace_all(&head.join(" "), "$1 ").to_string();
        let body = dots.replace_all(body, " ... ");
        let body = space.replace_all(&body, " ");
        let body = quotes.replace_all(bracton::text::strip(&body), "\"").to_string();
        let line: String = format!("{}\t{}", head, body).chars().map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{2b9}' => "'".to_string(),
            '\u{2013}' | '\u{2014}' => "-".to_string(),
            '\u{2026}' => "...".to_string(),
            '\u{2044}' => "/".to_string(),
            c => c.to_string(),
        }).collect();
        lines.push(line);
    }
    for (i, name) in site.shelf().iter().enumerate() {
        let part = &lines[(i * TEXT).min(lines.len())..((i + 1) * TEXT).min(lines.len())];
        write(&site.out.join(name), part.join("\n") + "\n");
    }
}

/// A short hash of built files, to put in the address they are asked for at.
/// A build from before the edition moved under irs/: what it made (the pictures, the PDFs, the text
/// of the pages, which take long to make again) is moved there, rather than made again beside it.
fn moved_under(site: &Site) {
    if site.out.exists() || !site.top.exists() {
        return;
    }
    std::fs::create_dir_all(&site.out).unwrap();
    for entry in std::fs::read_dir(&site.top).unwrap().flatten() {
        let from = entry.path();
        if from == site.out {
            continue;
        }
        let to = site.out.join(entry.file_name());
        std::fs::rename(&from, &to).unwrap_or_else(|e| fail(format!("{} to {}: {}", from.display(), to.display(), e)));
    }
}

fn stamp(site: &Site, names: &[&str]) -> String {
    let mut h = Sha256::new();
    for name in names {
        h.update(std::fs::read(site.out.join(name)).unwrap_or_else(|e| fail(format!("{}: {}", name, e))));
    }
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect::<String>()[..10].to_string()
}

/// The files directly in a directory with that extension, in order of name.
fn sorted_in(dir: &Path, ext: &str) -> Vec<PathBuf> {
    bracton::fs::files_in(dir).into_iter().filter(|p| p.extension() == Some(OsStr::new(ext))).collect()
}

/// What the browser works the ledgers out on: the interpreter, compiled to WebAssembly, and the files
/// it reads: the rules they ask of, what was published that they rest on (the price indexes and
/// the Tax Table), and the project file that roots them: each file's text by its path, as JSON,
/// which any host serves.
fn engine(site: &Site) {
    let root = &site.root;
    let mut files = sorted_in(&root.join("rules").join("title26"), "brac");
    files.push(root.join("bracton.toml"));
    let published = root.join("cases").join("title26");
    files.extend(sorted_in(&published.join("price_indexes"), "csv"));
    files.push(published.join("tax_tables.brac"));
    files.extend(sorted_in(&published.join("tax_tables"), "csv"));
    let mut texts = Map::new();
    for f in files {
        texts.insert(f.strip_prefix(root).unwrap().to_string_lossy().to_string(), json!(read(&f)));
    }
    write(&site.out.join("engine.json"), Json::Object(texts).to_string());
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    // what cargo says it built, wherever its target directory is; its warnings and errors as usual
    let built = Command::new(cargo).current_dir(root)
        .args(["build", "--release", "--target", "wasm32-unknown-unknown", "-p", "bracton-engine",
               "--message-format=json-render-diagnostics"])
        .stderr(Stdio::inherit()).output().unwrap_or_else(|e| fail(format!("cargo: {}", e)));
    if !built.status.success() {
        fail("the interpreter did not build for wasm32-unknown-unknown: rustup target add wasm32-unknown-unknown");
    }
    let wasm = String::from_utf8_lossy(&built.stdout).lines()
        .filter_map(|line| serde_json::from_str::<Json>(line).ok())
        .filter(|m| m["reason"] == "compiler-artifact" && m["target"]["name"] == "bracton_engine")
        .flat_map(|m| m["filenames"].as_array().cloned().unwrap_or_default())
        .filter_map(|f| f.as_str().map(PathBuf::from))
        .find(|f| f.extension() == Some(OsStr::new("wasm")))
        .unwrap_or_else(|| fail("cargo built no bracton_engine.wasm"));
    std::fs::copy(&wasm, site.out.join("engine.wasm")).unwrap_or_else(|e| fail(format!("{}: {}", wasm.display(), e)));
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut site = Site::new();
    if let Some(i) = argv.iter().position(|a| a == "--check") {
        // each cite of those files against the printed text, and nothing built
        let cwd = std::env::current_dir().unwrap();
        let wanted: Vec<String> = argv[i + 1..].iter().map(|f| {
            let p = if site.root.join(f).exists() { site.root.join(f) } else { cwd.join(f) };
            let p = bracton::fs::resolve(&p);
            p.strip_prefix(&site.root).map(|r| r.to_string_lossy().to_string()).unwrap_or_else(|_| f.clone())
        }).collect();
        let missing: Vec<&String> = wanted.iter().filter(|f| !site.rules.contains_key(*f)).collect();
        if !missing.is_empty() {
            fail(format!("not in rules in site/encoded.json: {}",
                missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
        }
        site.rules.retain(|f, _| wanted.contains(f));
        let pdf = site.fetched("title.pdf", site.title["pdf"].as_str().unwrap());
        let (files, passages) = located(&site, &pdf);
        let cites: usize = files.iter().flat_map(|(_, ls)| ls).map(|l| l.len()).sum();
        println!("{} cites, {} passages, all found as printed", cites, passages.len());
        return;
    }
    moved_under(&site);
    std::fs::create_dir_all(&site.out).unwrap();
    let pdf = site.fetched("title.pdf", site.title["pdf"].as_str().unwrap());
    let (files, passages) = located(&site, &pdf);
    let images = argv.iter().any(|a| a == "--images");
    let shelf = site.shelf();
    if images || !shelf.iter().all(|f| site.out.join(f).exists()) {
        texts(&site, &pdf);
    }
    let mut data = Map::new();
    for k in ["edition", "title", "name", "pages", "subtitles", "parts"] {
        data.insert(k.into(), site.title[k].clone());
    }
    let stubs: BTreeSet<&String> = files.iter().flat_map(|(f, _)| &f.stubs).collect();
    data.insert("files".into(), files_json(&files));
    data.insert("passages".into(), Json::Array(passages.clone()));
    data.insert("levels".into(), levels_json());
    data.insert("chunk".into(), json!(CHUNK));
    data.insert("points".into(), json!([POINTS.0 as i64, POINTS.1 as i64]));
    data.insert("head".into(), json!(HEAD as i64));
    data.insert("stubs".into(), json!(stubs));
    let shelf_names: Vec<&str> = shelf.iter().map(|s| s.as_str()).collect();
    data.insert("text".into(), json!({"per": TEXT, "files": shelf.len(), "v": stamp(&site, &shelf_names)}));
    for name in ["plane.js", "find.js", "engine.js"] {
        write(&site.out.join(name), read(&site.here.join(name)));
    }
    // the icon in the tab: the section sign on a sheet, and a picture of it for a browser that takes no SVG
    for name in ["favicon.svg", "favicon.png"] {
        std::fs::copy(site.here.join(name), site.out.join(name)).unwrap_or_else(|e| fail(format!("{}: {}", name, e)));
    }
    engine(&site);
    // the form's presets: the list in the data, each scenario's answers fetched when it is chosen
    let presets: Json = serde_json::from_str(&read(&site.here.join("presets.json"))).unwrap();
    write(&site.out.join("presets.json"), presets.to_string());
    // A host may let a browser keep a file a while (GitHub Pages: ten minutes), so each is asked for
    // at an address that changes with what is in it: the page names the scripts and data so, and
    // the data names the interpreter's, which the worker passes on to what it fetches.
    // and how many bytes of it the page fetches, for the bar that shows it coming as the page opens
    let bytes: u64 = ["engine.wasm", "engine.json"].iter()
        .map(|n| std::fs::metadata(site.out.join(n)).unwrap_or_else(|e| fail(format!("{}: {}", n, e))).len()).sum();
    data.insert("engine".into(), json!({"v": stamp(&site, &["engine.js", "engine.json", "engine.wasm"]), "bytes": bytes}));
    let list: Vec<Json> = presets.as_array().unwrap().iter()
        .map(|p| json!({"name": p["name"], "status": p["status"], "tax": p["tax"]})).collect();
    data.insert("presets".into(), json!({"v": stamp(&site, &["presets.json"]), "list": list}));
    write(&site.out.join("data.js"), format!("window.CODE = {};\n", Json::Object(data)));
    let mut page = read(&site.here.join("page.html"));
    for name in ["data.js", "plane.js", "find.js"] {
        page = page.replace(&format!("<script src=\"{}\">", name), &format!("<script src=\"{}?v={}\">", name, stamp(&site, &[name])));
    }
    for name in ["favicon.svg", "favicon.png"] {
        page = page.replace(&format!("href=\"{}\"", name), &format!("href=\"{}?v={}\"", name, stamp(&site, &[name])));
    }
    write(&site.out.join("index.html"), format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1, viewport-fit=cover\">\n\
         <style>body{{margin:0}}[hidden]{{display:none!important}}</style>\n{}</body>\n</html>\n",
        page.replacen("</style>\n", "</style>\n</head>\n<body>\n", 1)));
    write(&site.top.join(".nojekyll"), "");
    // the front page: the README, with the ways on to the edition, the primer and the source
    for name in ["favicon.svg", "favicon.png"] {
        std::fs::copy(site.out.join(name), site.top.join(name)).unwrap_or_else(|e| fail(format!("{}: {}", name, e)));
    }
    // the picture a link to any of them shows: pages of the title beside their Bracton
    std::fs::copy(site.here.join("og.jpg"), site.top.join("og.jpg")).unwrap_or_else(|e| fail(format!("og.jpg: {}", e)));
    let icon = |name: &str| format!("{}?v={}", name, stamp(&site, &[name]));
    write(&site.top.join("index.html"), landing::front(&read(&site.root.join("README.md")), &icon("favicon.svg"), &icon("favicon.png")));
    // the primer, from primer.md as it is now, with its contents at the top
    std::fs::create_dir_all(site.top.join("primer")).unwrap();
    let up = |name: &str| format!("../{}", icon(name));
    write(&site.top.join("primer").join("index.html"), landing::primer(&read(&site.root.join("primer.md")), &up("favicon.svg"), &up("favicon.png")));
    if images || !site.out.join(format!("a{}_0.webp", WIDTHS[0])).exists() {
        pictures(&site, &pdf);
    }
    if images || !site.out.join("c000.pdf").exists() {
        chunks(&site, &pdf);
    }
    let mut sizes: BTreeMap<&str, u64> = BTreeMap::new();
    let mut count = 0;
    for e in std::fs::read_dir(&site.out).unwrap().flatten() {
        count += 1;
        let p = e.path();
        let kind = match p.extension().and_then(|x| x.to_str()) {
            Some("webp") => "pictures",
            Some("pdf") => "PDF",
            Some("txt") => "text",
            _ => "page",
        };
        *sizes.entry(kind).or_default() += e.metadata().map(|m| m.len()).unwrap_or(0);
    }
    let pages: BTreeSet<i64> = passages.iter().flat_map(|p| p["wash"].as_array().unwrap().iter().map(|r| r[0].as_i64().unwrap())).collect();
    println!("{} passages on {} pages; {} in {} files", passages.len(), pages.len(),
        sizes.iter().map(|(k, v)| format!("{} {:.1} MB", k, *v as f64 / 1e6)).collect::<Vec<_>>().join(", "), count);
}
