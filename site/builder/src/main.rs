//! Build the companion site: every official page of a title on one plane, with Bracton beside the
//! pages it encodes.
//!
//!     cargo run --release -p site-build                what changed since the last build (all editions)
//!     cargo run --release -p site-build -- --only wa   only one edition (e.g. irs, wa, state/wa, king, county/king)
//!     cargo run --release -p site-build -- --images    the page images, PDFs and text too, from scratch
//!     cargo run --release -p site-build -- --check rules/title26/sec11.brac
//!                                                      each cite of those files against the printed
//!                                                      text, and nothing built
//!
//! Needs poppler's pdftoppm, pdftotext, pdftocairo and pdfunite, cwebp, curl, and the
//! wasm32-unknown-unknown target, for the interpreter the form runs on. What it fetches is kept in
//! site/cache, and the site is written to site/build: a static folder, as GitHub Pages serves one:
//! the front page, the README, at its top, the primer on the language, from primer.md, under
//! primer/, federal tax law under irs/, state tax codes under state/<xx>/, and county codes under
//! county/<name>/.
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
mod index;
mod kcc;
mod landing;
mod markdown;
mod rcw;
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
const HEAD: f64 = 50.0; // default running head (Title 26), in points from the top

fn unit() -> f64 {
    850.0 / POINTS.0 // the page script draws a page 850 wide
}

pub fn fail(text: impl AsRef<str>) -> ! {
    eprintln!("{}", text.as_ref());
    std::process::exit(1)
}

struct Site {
    id: String, // "irs", "state/wa", or "county/king"
    here: PathBuf,
    dir: PathBuf,
    root: PathBuf,
    cache: PathBuf,
    top: PathBuf, // the site: its front page, and the editions under it
    out: PathBuf, // this edition: irs/, state/wa/, or county/king/
    presets_path: Option<PathBuf>,
    title: Json,
    pages: usize,
    source: String, // "usc", "rcw", or "kcc"
    document: String, // the document and edition it prints, as a cite names it: USC26@2024
    head: f64,
    foot: f64,
    two_column: bool,
    rules: IndexMap<String, Vec<String>>,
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

fn load_encoded(path: &Path) -> IndexMap<String, Vec<String>> {
    let encoded: Json = serde_json::from_str(&read(path)).unwrap();
    encoded["rules"].as_object().unwrap().iter()
        .map(|(k, v)| (k.clone(), v.as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect()))
        .collect()
}

impl Site {
    fn irs(here: &Path, root: &Path) -> Site {
        let title: Json = serde_json::from_str(&read(&here.join("title26.json"))).unwrap();
        let rules = load_encoded(&here.join("encoded.json"));
        let pages = title["pages"].as_u64().unwrap() as usize;
        let document = title["document"].as_str().unwrap_or_else(|| fail("title26.json: no document")).to_string();
        Site {
            id: "irs".into(),
            here: here.to_path_buf(),
            dir: here.to_path_buf(),
            root: root.to_path_buf(),
            cache: here.join("cache"),
            top: here.join("build"),
            out: here.join("build").join("irs"),
            presets_path: Some(here.join("presets.json")),
            title,
            pages,
            source: "usc".into(),
            document,
            head: HEAD,
            foot: POINTS.1,
            two_column: true,
            rules,
        }
    }

    fn subdir(here: &Path, root: &Path, group: &str, code: &str, dir: &Path) -> Site {
        let title: Json = serde_json::from_str(&read(&dir.join("code.json"))).unwrap();
        let rules = load_encoded(&dir.join("encoded.json"));
        let pages = title["pages"].as_u64().unwrap() as usize;
        let source = title.get("source").and_then(|v| v.as_str()).unwrap_or("rcw").to_string();
        let document = title["document"].as_str().unwrap_or_else(|| fail(format!("{}: no document", code))).to_string();
        let head = title.get("head").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let foot = title.get("foot").and_then(|v| v.as_f64()).unwrap_or(POINTS.1);
        let two_column = title.get("twoColumn").and_then(|v| v.as_bool()).unwrap_or(false);
        let presets = dir.join("presets.json");
        let cache = if group == "state" {
            here.join("cache").join(code)
        } else {
            here.join("cache").join(group).join(code)
        };
        Site {
            id: format!("{}/{}", group, code),
            here: here.to_path_buf(),
            dir: dir.to_path_buf(),
            root: root.to_path_buf(),
            cache,
            top: here.join("build"),
            out: here.join("build").join(group).join(code),
            presets_path: presets.exists().then_some(presets),
            title,
            pages,
            source,
            document,
            head,
            foot,
            two_column,
            rules,
        }
    }

    /// All configured editions: federal (`irs`), each `site/state/<xx>/`, and each `site/county/<name>/`.
    fn editions() -> Vec<Site> {
        let here = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let root = here.parent().unwrap().to_path_buf();
        let mut out = vec![Site::irs(&here, &root)];
        for group in ["state", "county"] {
            let group_dir = here.join(group);
            if let Ok(entries) = std::fs::read_dir(&group_dir) {
                let mut dirs: Vec<(String, PathBuf)> = entries.flatten()
                    .filter_map(|e| {
                        let p = e.path();
                        if p.is_dir() && p.join("code.json").exists() && p.join("encoded.json").exists() {
                            Some((e.file_name().to_string_lossy().to_string(), p))
                        } else {
                            None
                        }
                    })
                    .collect();
                dirs.sort_by(|a, b| a.0.cmp(&b.0));
                for (code, dir) in dirs {
                    out.push(Site::subdir(&here, &root, group, &code, &dir));
                }
            }
        }
        out
    }

    fn matches_filter(&self, filter: &str) -> bool {
        let f = filter.trim_matches('/');
        self.id == f
            || self.id.strip_prefix("state/") == Some(f)
            || self.id.strip_prefix("county/") == Some(f)
    }

    fn shelf(&self) -> Vec<String> {
        (0..self.pages.div_ceil(TEXT)).map(|i| format!("t{:02}.txt", i)).collect()
    }

    /// A file from the publisher, kept from one build to the next.
    pub(crate) fn fetched(&self, name: &str, url: &str) -> PathBuf {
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
                    if name.ends_with(".pdf") {
                        let mut head = [0u8; 5];
                        let ok = std::fs::File::open(&part).and_then(|mut f| f.read_exact(&mut head)).is_ok()
                            && &head == b"%PDF-";
                        if !ok {
                            let _ = std::fs::remove_file(&part);
                            fail(format!("{} did not return a PDF", url));
                        }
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

    /// The edition's full PDF: local copy beside `code.json` when pinned, fetched directly when
    /// single, or united from component title PDFs.
    fn pdf_path(&self) -> PathBuf {
        if let Some(url) = self.title.get("pdf").and_then(|v| v.as_str()) {
            let local = self.dir.join("title.pdf");
            return if local.exists() { local } else { self.fetched("title.pdf", url) };
        }
        let pdfs = self.title.get("pdfs").and_then(|v| v.as_array())
            .unwrap_or_else(|| fail(format!("{}: code config has neither pdf nor pdfs", self.id)));
        let parts: Vec<PathBuf> = pdfs.iter()
            .map(|p| {
                let name = p["name"].as_str().unwrap();
                let local = self.dir.join(name);
                if local.exists() { local } else { self.fetched(name, p["url"].as_str().unwrap()) }
            })
            .collect();
        if parts.len() == 1 {
            return parts[0].clone();
        }
        std::fs::create_dir_all(&self.cache).unwrap();
        let combined = self.cache.join("combined.pdf");
        let stale = !combined.exists() || {
            let out_m = std::fs::metadata(&combined).and_then(|m| m.modified()).ok();
            parts.iter().any(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok() > out_m)
        };
        if stale {
            let part = self.cache.join("combined.pdf.part");
            let mut cmd = Command::new("pdfunite");
            for p in &parts {
                cmd.arg(p);
            }
            cmd.arg(&part);
            run(&mut cmd);
            std::fs::rename(&part, &combined).unwrap();
        }
        combined
    }

    fn text_url(&self, chapter: &str) -> String {
        self.title["text"].as_str().unwrap().replace("{}", chapter)
    }

    /// For a chapter code (e.g. "82A.04" or "4A.500"), its 1-based `(first_page, last_page)` in `parts`.
    /// When `inclusive` is true (KCC, where chapters flow continuously without page breaks),
    /// includes the page where the next chapter starts.
    fn chapter_pages(&self, chap: &str, inclusive: bool) -> (usize, usize) {
        let parts = self.title["parts"].as_array().unwrap();
        let idx = parts.iter().position(|p| p.get("chap").and_then(|v| v.as_str()) == Some(chap))
            .unwrap_or_else(|| fail(format!("{}: no chapter {} in parts", self.id, chap)));
        let first = parts[idx]["page"].as_u64().unwrap() as usize;
        let last = if idx + 1 < parts.len() {
            let next = parts[idx + 1]["page"].as_u64().unwrap() as usize;
            if inclusive { next.max(first) } else { next.saturating_sub(1).max(first) }
        } else {
            self.pages
        };
        (first, last)
    }

    fn rules_dirs(&self) -> Vec<String> {
        if let Some(arr) = self.title.get("rulesDirs").and_then(|v| v.as_array()) {
            return arr.iter().filter_map(|v| v.as_str().map(String::from)).collect();
        }
        vec!["rules/title26".to_string()]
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
    fn new(pdf: &Path, first: usize, last: usize, head: f64, foot: f64, sort_lines: bool) -> Printed {
        let xml = run(Command::new("pdftotext").args(["-bbox", "-f", &first.to_string(), "-l", &last.to_string()]).arg(pdf).arg("-"));
        let word = re!(r#"<page |<word xMin="[\d.]+" yMin="[\d.]+" xMax="[\d.]+" yMax="[\d.]+">.*?</word>"#);
        let (mut words, mut owner, mut text) = (vec![], vec![], String::new());
        let mut page_items: Vec<(f64, f64, f64, f64, String)> = vec![];
        let flush_page = |page: usize, items: &mut Vec<(f64, f64, f64, f64, String)>,
                          words: &mut Vec<(usize, f64, f64, f64, f64)>, owner: &mut Vec<usize>, text: &mut String| {
            if items.is_empty() {
                return;
            }
            let emit = |items: &[(f64, f64, f64, f64, String)],
                        words: &mut Vec<(usize, f64, f64, f64, f64)>, owner: &mut Vec<usize>, text: &mut String| {
                for (x0, y0, x1, y1, n) in items {
                    owner.extend(std::iter::repeat_n(words.len(), n.len()));
                    *text += n;
                    words.push((page, *x0, *y0, *x1, *y1));
                }
            };
            if !sort_lines {
                emit(items, words, owner, text);
                items.clear();
                return;
            }
            items.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.total_cmp(&b.0)));
            let mut line_y = items[0].1;
            let mut line: Vec<(f64, f64, f64, f64, String)> = vec![];
            for item in items.drain(..) {
                if !line.is_empty() && (item.1 - line_y).abs() >= 2.5 {
                    line.sort_by(|a, b| a.0.total_cmp(&b.0));
                    emit(&line, words, owner, text);
                    line.clear();
                }
                if line.is_empty() {
                    line_y = item.1;
                }
                line.push(item);
            }
            if !line.is_empty() {
                line.sort_by(|a, b| a.0.total_cmp(&b.0));
                emit(&line, words, owner, text);
            }
        };
        let mut page = first - 1;
        for m in word.find_iter(&xml).map(|m| m.as_str()) {
            if m == "<page " {
                flush_page(page, &mut page_items, &mut words, &mut owner, &mut text);
                page += 1;
                continue;
            }
            // <word xMin="x0" yMin="y0" xMax="x1" yMax="y1">the word</word>, as the pattern has it
            let parts: Vec<&str> = m.splitn(9, '"').collect();
            let f = |i: usize| parts[i].parse::<f64>().unwrap();
            let y0 = f(3);
            let y1 = f(7);
            if y1 > head && y0 < foot {
                // below the running head and above the running footer
                let said = &parts[8][1..parts[8].len() - "</word>".len()];
                let n = if said.contains('&') {
                    norm(&said.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
                        .replace("&quot;", "\"").replace("&apos;", "'"))
                } else {
                    norm(said)
                };
                page_items.push((f(1), y0, f(5), y1, n));
            }
        }
        flush_page(page, &mut page_items, &mut words, &mut owner, &mut text);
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

    /// Where a note names a provision of a public law, PL103-66.13201(d), by as much of it as the
    /// note gives: for a cite of it that quotes nothing.
    fn named(&self, place: &str) -> Option<Run> {
        let law = re!(r"^PL(\d+)-(\d+)\.(\d+)((?:\([^)]+\))*)$").captures(place)?;
        let parts: Vec<&str> = re!(r"\(([^)]+)\)").captures_iter(&law[4]).map(|c| c.get(1).unwrap().as_str()).collect();
        (0..=parts.len()).rev().find_map(|keep| {
            let pattern = format!("publ{}{}(?:[a-z0-9]{{0,60}}?[a-z])?{}{}(?![0-9])", &law[1], &law[2], &law[3], parts[..keep].concat());
            let re = fancy_regex::Regex::new(&pattern).unwrap();
            re.find(&self.text).ok().flatten().map(|m| (m.start(), m.end()))
        })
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
        if n.len() >= 30 {
            self.aligned(t(at), start)
        } else if before.is_empty() && after.is_empty() {
            self.find(t(at), start).map(|r| vec![r])
        } else {
            None
        }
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

/// A cite's link: to a passage printed, or, for law the site does not print, to where it is published.
struct Link {
    passage: Option<usize>, // which, of the passages in order
    url: Option<String>,
    line: usize,
    phrase: Option<Vec<Json>>,
}

/// A file, and the links of each of its blocks.
type Linked = (cites::File, Vec<Vec<Link>>);

/// The files' blocks, and the passages they cite with where each is printed. Stops at a cite the
/// printed text does not bear out.
/// The text of each section of the chapters the encoded files are in, by its number.
fn sections(site: &Site, pdf: &Path) -> BTreeMap<String, Json> {
    // each chapter read once, in the order of the last time a file names it, so that a section
    // in two is as the last read has it
    let mut chapters: IndexSet<&String> = IndexSet::new();
    for chapter in site.rules.values().flatten() {
        chapters.shift_remove(chapter);
        chapters.insert(chapter);
    }
    let mut text: BTreeMap<String, Json> = BTreeMap::new();
    if site.source == "rcw" {
        let ranges: Vec<(usize, usize)> = chapters.iter().map(|c| site.chapter_pages(c, false)).collect();
        for sections in parallel(&ranges, |&(first, last)| rcw::sections(pdf, first, last, site.foot)) {
            text.extend(sections);
        }
    } else if site.source == "kcc" {
        let ranges: Vec<(usize, usize)> = chapters.iter().map(|c| site.chapter_pages(c, true)).collect();
        for sections in parallel(&ranges, |&(first, last)| kcc::sections(pdf, first, last, site.head, site.foot)) {
            text.extend(sections);
        }
    } else {
        let pages: Vec<PathBuf> = chapters.iter().map(|c| site.fetched(&format!("{}.htm", c), &site.text_url(c))).collect();
        for sections in parallel(&pages, |page| usc::sections(&read(page))) {
            text.extend(sections);
        }
    }
    text
}

/// The paragraph a cite of a place in a section is shown by: the one at that place, or, for a
/// whole section or a subdivision with only a heading of its own, the first under it.
fn passage_at(paras: &[Json], path: &str) -> Option<usize> {
    let body = |x: &Json| x["h"] == 0;
    paras.iter().position(|x| x["c"] == path && body(x))
        .or_else(|| paras.iter().position(|x| x["c"].as_str().map(|c| c.starts_with(path)).unwrap_or(false) && body(x)))
}

fn located(site: &Site, pdf: &Path) -> (Vec<Linked>, Vec<Json>) {
    let files: Vec<cites::File> = parallel(&site.rules.keys().collect::<Vec<_>>(), |f| cites::cited(&site.root, &site.root.join(f)))
        .into_iter().map(|f| f.unwrap_or_else(|e| fail(e))).collect();
    let text = sections(site, pdf);
    let mut starts: Vec<usize> = text.values().map(|s| s["page"].as_u64().unwrap() as usize).collect();
    starts.sort();
    let place_re = if site.source == "rcw" {
        re!(r"^(\d+[A-Z]?\.\d+[A-Z]?\.\d+[A-Z]?)((?:\([^)]+\))*)$")
    } else if site.source == "kcc" {
        re!(r"^(\d+[A-Z]?\.\d+[A-Z]?\.\d+[A-Z]?)((?:\.[A-Za-z0-9]+)*)$")
    } else {
        re!(r"^(\d+[A-Z]*)((?:\([^)]+\))*)$")
    };
    // the section a cite is under: its own, or, for a provision set out as a note, the one whose
    // notes the file's public laws are in
    let section = |f: &cites::File, place: &str| -> Option<String> {
        match place_re.captures(place) {
            Some(m) if text.contains_key(&m[1]) => Some(m[1].to_string()),
            _ => f.noted.clone(),
        }
    };
    // A cite names law the site does not print where it is of another document or edition, or
    // where it quotes nothing of a section whose text was not fetched: it points there.
    // A provision of a public law is found where the notes name it, words or none.
    let pointer = |c: &cites::Cite| -> bool {
        let law = c.place.starts_with("PL") && c.place.contains('.');
        c.outside || (c.words.is_empty() && !law && !place_re.captures(&c.place).map(|m| text.contains_key(&m[1])).unwrap_or(false))
    };
    // the pages of each section cited, read all at once
    let cited: IndexSet<String> = files.iter()
        .flat_map(|f| f.blocks.iter().flat_map(|b| &b.cites).filter(|c| !pointer(c)).filter_map(|c| section(f, &c.place)))
        .filter(|number| text.contains_key(number)).collect();
    let cited: Vec<String> = cited.into_iter().collect();
    let read_printed = parallel(&cited, |number| {
        let page = text[number]["page"].as_u64().unwrap() as usize;
        let after = starts.iter().find(|&&s| s > page).copied().unwrap_or(site.pages);
        Printed::new(pdf, page, (after + 1).min(page + 40).min(site.pages), site.head, site.foot,
            site.source == "rcw" || site.source == "kcc")
    });
    let printed: BTreeMap<String, Printed> = cited.into_iter().zip(read_printed).collect();
    let mut found: IndexMap<String, Passage> = IndexMap::new();
    let mut out = vec![];
    for f in files {
        let mut all_links = vec![];
        for block in &f.blocks {
            let mut links = vec![];
            for cite in &block.cites {
                let (place, words) = (cite.place.as_str(), cite.words.as_str());
                if pointer(cite) {
                    let url = Some(cite.url.clone()).filter(|u| !u.is_empty());
                    links.push(Link { passage: None, url, line: cite.line, phrase: None });
                    continue;
                }
                let at_where = format!("{}:{}: cites {}", f.path, block.line + cite.line, place);
                let m = place_re.captures(place);
                let in_text = m.as_ref().map(|m| text.contains_key(&m[1])).unwrap_or(false);
                let number = if in_text { m.as_ref().unwrap()[1].to_string() } else {
                    f.noted.clone()
                        .unwrap_or_else(|| fail(format!("{}: not a subsection of a section whose text was fetched", at_where)))
                };
                let sec = &text[&number];
                let p = &printed[&number];
                if !in_text {
                    // a provision set out as a note under the section
                    let hit = if words.is_empty() { p.named(place) } else { p.noted(place, words) };
                    if hit.is_none() && words.is_empty() {
                        // named nowhere in the notes printed: where it is published
                        links.push(Link { passage: None, url: Some(cite.url.clone()).filter(|u| !u.is_empty()), line: cite.line, phrase: None });
                        continue;
                    }
                    let Some(hit) = hit else {
                        fail(format!("{}: the notes under section {} do not say \"{}\"", at_where, number, words))
                    };
                    let key = format!("{}\u{0}{}\u{0}{:?}", number, place, hit);
                    let wash = p.rects(hit);
                    let (passage, _) = found.insert_full(key, Passage { sec: number.clone(), cite: place.to_string(), runs: vec![hit],
                                                                         head: 0, wash: wash.clone() });
                    links.push(Link { passage: Some(passage), url: None, line: cite.line, phrase: Some(wash) });
                    continue;
                }
                let path = m.as_ref().unwrap()[2].to_string();
                let para_path = if site.source == "kcc" {
                    path.split('.').filter(|s| !s.is_empty()).map(|s| format!("({})", s)).collect::<String>()
                } else {
                    path.clone()
                };
                let key = format!("{}\u{0}{}", number, path);
                let passage = match found.get_index_of(&key) {
                    Some(i) => i,
                    None => {
                        let paras = sec["paras"].as_array().unwrap();
                        let Some(at) = passage_at(paras, &para_path) else {
                            fail(format!("{}: section {} has no {}", at_where, number, path))
                        };
                        let title: String = sec["title"].as_str().unwrap().chars().take(30).collect();
                        let head = if site.source == "rcw" {
                            p.find(&format!("RCW {} {}", number, title), 0)
                                .or_else(|| p.find(&format!("RCW {}", number), 0))
                                .unwrap_or((0, 0))
                        } else if site.source == "kcc" {
                            // If a chapter's TOC appears earlier on the same page as the section,
                            // skip past the TOC entry to the section body's own heading.
                            let pat = format!("{} {}", number, title);
                            let first = p.find(&pat, 0).or_else(|| p.find(&number, 0));
                            match first {
                                Some((_, end)) => p.find(&pat, end).or(first).unwrap_or((0, 0)),
                                None => (0, 0),
                            }
                        } else {
                            p.find(&format!("{} {}", number, title), 0).unwrap_or((0, 0))
                        };
                        let Some(runs) = p.placed(paras, at, head.1) else {
                            fail(format!("{}: not printed as the text has it", at_where))
                        };
                        let wash = runs.iter().flat_map(|&r| p.rects(r)).collect();
                        found.insert_full(key, Passage { sec: number.clone(), cite: path, runs, head: head.1, wash }).0
                    }
                };
                let mut link = Link { passage: Some(passage), url: None, line: cite.line, phrase: None };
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
    // the passages in the order they are printed: by page, column (for two-column codes), and how far down
    let two_col = site.two_column;
    let first_rect = |p: &Passage| -> (i64, bool, f64) {
        let w = p.wash[0].as_array().unwrap();
        (w[0].as_i64().unwrap(), two_col && w[1].as_f64().unwrap() > 425.0, w[2].as_f64().unwrap())
    };
    let mut order: Vec<usize> = (0..found.len()).collect();
    order.sort_by(|&a, &b| first_rect(&found[a]).partial_cmp(&first_rect(&found[b])).unwrap());
    let mut rank = vec![0; order.len()];
    for (i, &k) in order.iter().enumerate() {
        rank[k] = i;
    }
    for (_, links) in &mut out {
        for l in links.iter_mut().flatten() {
            l.passage = l.passage.map(|p| rank[p]);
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
                if let Some(p) = l.passage {
                    m.insert("p".into(), json!(p));
                }
                if let Some(url) = &l.url {
                    m.insert("url".into(), json!(url));
                }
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
            println!("{}: pictures through page {}", site.id, last);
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
            println!("{}: PDF through page {}", site.id, last);
        }
    });
}

/// The words of every page, for the search: a page to a line, the sections or chapter its running
/// head/footer names, a tab, and the body text, as poppler reads it (a word broken over two lines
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
    let (heads, bodies) = if site.source == "rcw" {
        let (h, b) = (band(site.foot, POINTS.1 - site.foot), band(site.head, site.foot - site.head));
        (h.join().unwrap(), b.join().unwrap())
    } else if site.source == "kcc" {
        let b = band(site.head, site.foot - site.head).join().unwrap();
        let parts = site.title["parts"].as_array().unwrap();
        let h: Vec<String> = (1..=site.pages).map(|pg| {
            parts.iter().rev()
                .find(|p| p["page"].as_u64().unwrap() as usize <= pg)
                .and_then(|p| p["label"].as_str())
                .unwrap_or("")
                .to_string()
        }).collect();
        (h, b)
    } else {
        let (h, b) = (band(0.0, site.head), band(site.head, POINTS.1 - site.head));
        (h.join().unwrap(), b.join().unwrap())
    };
    let sections = re!(r"(§+)\s*");
    let rcw_head = re!(r"(?:Chapter\s+\d+[A-Z]?\.\d+[A-Z]?\s+RCW|Title\s+\d+[A-Z]?\s+RCW)");
    let dots = re!(r"\.{3,}(?: ?\.)*");
    let space = re!(r"\s+");
    let quotes = re!("\u{2018}\u{2018}|\u{2019}\u{2019}");
    let mut lines = vec![];
    for (head, body) in heads.iter().zip(&bodies) {
        let head = if site.source == "rcw" {
            rcw_head.find(head).map(|m| space.replace_all(m.as_str(), " ").into_owned()).unwrap_or_default()
        } else if site.source == "kcc" {
            head.clone()
        } else {
            let h: Vec<&str> = head.split('\n').filter(|w| w.contains('§')).collect();
            sections.replace_all(&h.join(" "), "$1 ").to_string()
        };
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

/// A build from before the edition moved under irs/: what it made (the pictures, the PDFs, the text
/// of the pages, which take long to make again) is moved there, rather than made again beside it.
fn moved_under(top: &Path, irs: &Path) {
    if irs.exists() || !top.exists() || top.join("state").exists() || top.join("county").exists() {
        return;
    }
    std::fs::create_dir_all(irs).unwrap();
    for entry in std::fs::read_dir(top).unwrap().flatten() {
        let from = entry.path();
        if from == irs {
            continue;
        }
        let to = irs.join(entry.file_name());
        std::fs::rename(&from, &to).unwrap_or_else(|e| fail(format!("{} to {}: {}", from.display(), to.display(), e)));
    }
}

fn stamp_in(dir: &Path, names: &[&str]) -> String {
    let mut h = Sha256::new();
    for name in names {
        h.update(std::fs::read(dir.join(name)).unwrap_or_else(|e| fail(format!("{}: {}", name, e))));
    }
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect::<String>()[..10].to_string()
}

/// The files directly in a directory with that extension, in order of name.
fn sorted_in(dir: &Path, ext: &str) -> Vec<PathBuf> {
    bracton::fs::files_in(dir).into_iter().filter(|p| p.extension() == Some(OsStr::new(ext))).collect()
}

/// Compile the WebAssembly interpreter once for all editions.
fn compile_wasm(root: &Path) -> PathBuf {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    // what cargo says it built, wherever its target directory is; its warnings and errors as usual
    let built = Command::new(cargo).current_dir(root)
        .args(["build", "--release", "--target", "wasm32-unknown-unknown", "-p", "bracton-engine",
               "--message-format=json-render-diagnostics"])
        .stderr(Stdio::inherit()).output().unwrap_or_else(|e| fail(format!("cargo: {}", e)));
    if !built.status.success() {
        fail("the interpreter did not build for wasm32-unknown-unknown: rustup target add wasm32-unknown-unknown");
    }
    String::from_utf8_lossy(&built.stdout).lines()
        .filter_map(|line| serde_json::from_str::<Json>(line).ok())
        .filter(|m| m["reason"] == "compiler-artifact" && m["target"]["name"] == "bracton_engine")
        .flat_map(|m| m["filenames"].as_array().cloned().unwrap_or_default())
        .filter_map(|f| f.as_str().map(PathBuf::from))
        .find(|f| f.extension() == Some(OsStr::new("wasm")))
        .unwrap_or_else(|| fail("cargo built no bracton_engine.wasm"))
}

/// What the browser works the ledgers out on: the interpreter, compiled to WebAssembly, and the files
/// it reads: the rules they ask of, what was published that they rest on, and the project file that
/// roots them with the documents they cite: each file's text by its path, as JSON, which any host
/// serves.
fn engine(site: &Site, wasm: &Path) {
    let root = &site.root;
    let mut files: Vec<PathBuf> = vec![];
    for dir in site.rules_dirs() {
        let p = root.join(&dir);
        if p.exists() {
            files.extend(sorted_in(&p, "brac"));
        }
    }
    files.push(root.join("bracton.toml"));
    let documents = root.join(bracton::cite::DIRECTORY);
    if documents.exists() {
        files.extend(sorted_in(&documents, "toml"));
    }
    if site.id == "irs" {
        let published = root.join("cases").join("title26");
        files.extend(sorted_in(&published.join("price_indexes"), "csv"));
        files.push(published.join("tax_tables.brac"));
        files.extend(sorted_in(&published.join("tax_tables"), "csv"));
    }
    let mut texts = Map::new();
    for f in files {
        texts.insert(f.strip_prefix(root).unwrap().to_string_lossy().to_string(), json!(read(&f)));
    }
    write(&site.out.join("engine.json"), Json::Object(texts).to_string());
    std::fs::copy(wasm, site.out.join("engine.wasm")).unwrap_or_else(|e| fail(format!("{}: {}", wasm.display(), e)));
}

/// Render `site/page.html` for an edition: for `irs`, exact existing HTML; for other editions,
/// substitute head metadata, brand link, aria labels, and Contribute copy from `code.json`.
fn render_page(site: &Site) -> String {
    let mut page = read(&site.here.join("page.html"));
    if site.id != "irs" {
        let page_title = site.title["pageTitle"].as_str().unwrap_or("Bracton");
        let desc = site.title["description"].as_str().unwrap_or("");
        let canonical = site.title["canonical"].as_str().unwrap_or("https://bractonlang.org/");
        let home = site.title["home"].as_str().unwrap_or("../../");
        let short_title = site.title["shortTitle"].as_str().unwrap_or(site.title["title"].as_str().unwrap_or("Code"));
        let code_name = site.title["name"].as_str().unwrap_or(short_title);
        page = page
            .replace(
                "<title>Formalizing the Internal Revenue Code in Bracton</title>",
                &format!("<title>{}</title>", page_title),
            )
            .replace(
                "Every page of the Internal Revenue Code along with its formal encoding in the Bracton language.",
                desc,
            )
            .replace("https://bractonlang.org/irs/", canonical)
            .replace(
                "Formalizing the Internal Revenue Code in Bracton",
                page_title,
            )
            .replace(
                r#"<a class="name" href="../" title="Bracton, the front page">Title 26 <span>with Bracton</span></a>"#,
                &format!(r#"<a class="name" href="{}" title="Bracton, the front page">{} <span>with Bracton</span></a>"#, home, short_title),
            )
            .replace(
                "Show an example ledger: one of IRS Direct File's test scenarios, its answers filled in",
                &format!("Show an example ledger for {}, its answers filled in", short_title),
            )
            .replace(
                "Help to encode Title 26 of the U.S. Code into Bracton!",
                &format!("Help to encode {} ({}) into Bracton!", short_title, code_name),
            )
            .replace(
                "Title 26 of the United States Code, page by page, with Bracton laid beside the pages it encodes",
                &format!("{}, page by page, with Bracton laid beside the pages it encodes", short_title),
            )
            .replace(
                "Every page of Title 26 laid out in rows under its title",
                &format!("Every page of {} laid out in rows under its title", short_title),
            );
    }
    for name in ["data.js", "plane.js", "find.js"] {
        page = page.replace(&format!("<script src=\"{}\">", name), &format!("<script src=\"{}?v={}\">", name, stamp_in(&site.out, &[name])));
    }
    for name in ["favicon.svg", "favicon.png"] {
        page = page.replace(&format!("href=\"{}\"", name), &format!("href=\"{}?v={}\"", name, stamp_in(&site.out, &[name])));
    }
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1, viewport-fit=cover\">\n\
         <style>body{{margin:0}}[hidden]{{display:none!important}}</style>\n{}</body>\n</html>\n",
        page.replacen("</style>\n", "</style>\n</head>\n<body>\n", 1)
    )
}

fn build_edition(site: &Site, wasm: &Path, images: bool) {
    std::fs::create_dir_all(&site.out).unwrap();
    let pdf = site.pdf_path();
    let (files, passages) = located(site, &pdf);
    let shelf = site.shelf();
    if images || !shelf.iter().all(|f| site.out.join(f).exists()) {
        texts(site, &pdf);
    }
    let mut data = Map::new();
    data.insert("source".into(), json!(site.source));
    for k in ["edition", "title", "name", "pages", "subtitles", "parts"] {
        data.insert(k.into(), site.title[k].clone());
    }
    for k in ["cols", "defaultYear", "storagePrefix", "orient"] {
        if let Some(v) = site.title.get(k) {
            data.insert(k.into(), v.clone());
        }
    }
    let stubs: BTreeSet<&String> = files.iter().flat_map(|(f, _)| &f.stubs).collect();
    data.insert("files".into(), files_json(&files));
    data.insert("passages".into(), Json::Array(passages.clone()));
    data.insert("levels".into(), levels_json());
    data.insert("chunk".into(), json!(CHUNK));
    data.insert("points".into(), json!([POINTS.0 as i64, POINTS.1 as i64]));
    data.insert("head".into(), json!(site.head as i64));
    if site.foot < POINTS.1 {
        data.insert("foot".into(), json!(site.foot as i64));
    }
    data.insert("stubs".into(), json!(stubs));
    let shelf_names: Vec<&str> = shelf.iter().map(|s| s.as_str()).collect();
    data.insert("text".into(), json!({"per": TEXT, "files": shelf.len(), "v": stamp_in(&site.out, &shelf_names)}));
    for name in ["plane.js", "find.js", "engine.js"] {
        write(&site.out.join(name), read(&site.here.join(name)));
    }
    // the icon in the tab: the section sign on a sheet, and a picture of it for a browser that takes no SVG
    for name in ["favicon.svg", "favicon.png"] {
        std::fs::copy(site.here.join(name), site.out.join(name)).unwrap_or_else(|e| fail(format!("{}: {}", name, e)));
    }
    engine(site, wasm);
    // the form's presets: the list in the data, each scenario's answers fetched when it is chosen
    let presets: Json = match &site.presets_path {
        Some(p) => serde_json::from_str(&read(p)).unwrap(),
        None => json!([]),
    };
    write(&site.out.join("presets.json"), presets.to_string());
    // A host may let a browser keep a file a while (GitHub Pages: ten minutes), so each is asked for
    // at an address that changes with what is in it: the page names the scripts and data so, and
    // the data names the interpreter's, which the worker passes on to what it fetches.
    // and how many bytes of it the page fetches, for the bar that shows it coming as the page opens
    let bytes: u64 = ["engine.wasm", "engine.json"].iter()
        .map(|n| std::fs::metadata(site.out.join(n)).unwrap_or_else(|e| fail(format!("{}: {}", n, e))).len()).sum();
    let mut eng = json!({"v": stamp_in(&site.out, &["engine.js", "engine.json", "engine.wasm"]), "bytes": bytes});
    if let Some(entry) = site.title.get("entry") {
        eng["entry"] = entry.clone();
    }
    if let Some(dirs) = site.title.get("rulesDirs") {
        eng["rulesDirs"] = dirs.clone();
    }
    data.insert("engine".into(), eng);
    let list: Vec<Json> = presets.as_array().unwrap().iter().map(|p| {
        let mut m = json!({"name": p["name"], "status": p["status"], "tax": p["tax"]});
        if let Some(label) = p.get("label") {
            m["label"] = label.clone();
        }
        m
    }).collect();
    let mut presets_meta = json!({"v": stamp_in(&site.out, &["presets.json"]), "list": list});
    if let Some(featured) = site.title.get("featured") {
        presets_meta["featured"] = featured.clone();
    }
    data.insert("presets".into(), presets_meta);
    write(&site.out.join("data.js"), format!("window.CODE = {};\n", Json::Object(data)));
    write(&site.out.join("index.html"), render_page(site));
    if images || !site.out.join(format!("a{}_0.webp", WIDTHS[0])).exists() {
        pictures(site, &pdf);
    }
    if images || !site.out.join("c000.pdf").exists() {
        chunks(site, &pdf);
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
    println!("{}: {} passages on {} pages; {} in {} files", site.id, passages.len(), pages.len(),
        sizes.iter().map(|(k, v)| format!("{} {:.1} MB", k, *v as f64 / 1e6)).collect::<Vec<_>>().join(", "), count);
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut editions = Site::editions();
    let root = editions[0].root.clone();
    let here = editions[0].here.clone();
    let top = editions[0].top.clone();

    if argv.iter().any(|a| a == "--index") {
        // the text of each section the rules cite, written to documents/, or, with --check,
        // compared with what is written there
        let check = argv.iter().any(|a| a == "--check");
        let only: Vec<String> = argv.windows(2).filter(|w| w[0] == "--only").map(|w| w[1].clone()).collect();
        let cited = index::cited(&root);
        let mut stale = 0;
        for site in editions.iter().filter(|e| only.is_empty() || only.iter().any(|f| e.matches_filter(f))) {
            let pdf = if site.source == "rcw" || site.source == "kcc" { site.pdf_path() } else { PathBuf::new() };
            let mut text = sections(site, &pdf);
            if site.source == "usc" {
                index::fetch_rest(site, &mut text, &cited);
            }
            stale += index::write(site, &text, &cited, check);
        }
        if check && stale > 0 {
            fail(format!("{} sections of documents/ are not as the text has them: \
                cargo run --release -p site-build -- --index", stale));
        }
        return;
    }

    if let Some(i) = argv.iter().position(|a| a == "--check") {
        // each cite of those files against the printed text, and nothing built
        let cwd = std::env::current_dir().unwrap();
        let wanted: Vec<String> = argv[i + 1..].iter().map(|f| {
            let p = if root.join(f).exists() { root.join(f) } else { cwd.join(f) };
            let p = bracton::fs::resolve(&p);
            p.strip_prefix(&root).map(|r| r.to_string_lossy().to_string()).unwrap_or_else(|_| f.clone())
        }).collect();
        let missing: Vec<&String> = wanted.iter()
            .filter(|f| !editions.iter().any(|e| e.rules.contains_key(*f)))
            .collect();
        if !missing.is_empty() {
            fail(format!("not in rules in any edition's encoded.json: {}",
                missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
        }
        let mut total_cites = 0usize;
        let mut total_outside = 0usize;
        let mut total_passages = 0usize;
        for site in &mut editions {
            site.rules.retain(|f, _| wanted.contains(f));
            if site.rules.is_empty() {
                continue;
            }
            let pdf = site.pdf_path();
            let (files, passages) = located(site, &pdf);
            let cites: usize = files.iter().flat_map(|(_, ls)| ls).map(|l| l.len()).sum();
            total_cites += cites;
            total_outside += files.iter().flat_map(|(_, ls)| ls).flatten().filter(|l| l.passage.is_none()).count();
            total_passages += passages.len();
        }
        println!("{} cites ({} of law printed elsewhere), {} passages, all found as printed", total_cites, total_outside, total_passages);
        return;
    }

    let only: Vec<String> = argv.windows(2).filter(|w| w[0] == "--only").map(|w| w[1].clone()).collect();
    let images = argv.iter().any(|a| a == "--images");
    if only.is_empty() {
        moved_under(&top, &top.join("irs"));
    }
    std::fs::create_dir_all(&top).unwrap();
    let wasm = compile_wasm(&root);

    let selected: Vec<&Site> = if only.is_empty() {
        editions.iter().collect()
    } else {
        let s: Vec<&Site> = editions.iter().filter(|e| only.iter().any(|f| e.matches_filter(f))).collect();
        if s.is_empty() {
            let avail: Vec<&str> = editions.iter().map(|e| e.id.as_str()).collect();
            fail(format!("unknown edition {:?} (available: {})", only, avail.join(", ")));
        }
        s
    };

    for site in selected {
        build_edition(site, &wasm, images);
    }

    // the front page: the README, with the ways on to the editions, the primer and the source
    let links = |prefix: &str| -> Vec<landing::EditionLink> {
        editions.iter()
            .filter(|e| e.id.starts_with(prefix))
            .map(|e| landing::EditionLink {
                path: format!("{}/", e.id),
                title: e.title["title"].as_str().unwrap_or(&e.id).to_string(),
                note: e.title["name"].as_str().unwrap_or("").to_string(),
            })
            .collect()
    };
    let states = links("state/");
    let counties = links("county/");
    write(&top.join(".nojekyll"), "");
    for name in ["favicon.svg", "favicon.png"] {
        std::fs::copy(here.join(name), top.join(name)).unwrap_or_else(|e| fail(format!("{}: {}", name, e)));
    }
    // the picture a link to any of them shows: pages of the title beside their Bracton
    std::fs::copy(here.join("og.jpg"), top.join("og.jpg")).unwrap_or_else(|e| fail(format!("og.jpg: {}", e)));
    let icon = |name: &str| format!("{}?v={}", name, stamp_in(&top, &[name]));
    write(&top.join("index.html"), landing::front(&read(&root.join("README.md")), &icon("favicon.svg"), &icon("favicon.png"), &states, &counties));
    // the primer, from primer.md as it is now, with its contents at the top
    std::fs::create_dir_all(top.join("primer")).unwrap();
    let up = |name: &str| format!("../{}", icon(name));
    write(&top.join("primer").join("index.html"), landing::primer(&read(&root.join("primer.md")), &up("favicon.svg"), &up("favicon.png"), &states, &counties));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cite_is_shown_by_its_paragraph_or_the_first_under_it() {
        let paras: Vec<Json> = [("(a)", 1), ("(a)", 0), ("(a)(1)", 0), ("(b)", 1), ("(b)(1)", 1), ("(b)(1)(A)", 0), ("(10)", 0)]
            .iter().map(|(c, h)| json!({"c": c, "h": h, "t": ""})).collect();
        assert_eq!(passage_at(&paras, "(a)"), Some(1)); // its own body, not its heading
        assert_eq!(passage_at(&paras, "(a)(1)"), Some(2));
        assert_eq!(passage_at(&paras, ""), Some(1)); // the whole section: its first body
        assert_eq!(passage_at(&paras, "(b)"), Some(5)); // only headings of its own
        assert_eq!(passage_at(&paras, "(1)"), None); // (10) is not under (1)
        assert_eq!(passage_at(&paras, "(c)"), None);
    }
}
