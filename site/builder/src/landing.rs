//! The site's front page: the repository's README, set as a page, with the ways on to the
//! interleaved edition of Title 26 (`irs/`) and to the source on GitHub.
//!
//! The README is read as Markdown of the little kind it is written in: headings, paragraphs, lists,
//! fenced code, inline code, and links, `[text](to)` and `<https://...>`. A link to a file of the
//! repository goes to it on GitHub; a paragraph that only links to the site itself is left out, as
//! the page is that site. Bracton in a fence is coloured as the sheets colour it.

const REPO: &str = "https://github.com/bmander/bracton";
/// The site's address, and the one it had before, which still forwards to it: a link to either from
/// the README is a link to this page.
const SITES: &[&str] = &["https://bractonlang.org", "https://bmander.github.io/bracton"];

fn is_site(to: &str) -> bool {
    let bare = to.trim_end_matches('/');
    SITES.iter().any(|s| bare == *s || bare == s.replacen("https://", "http://", 1))
}

/// The words the sheets colour as keywords.
const WORDS: &[&str] = &[
    "rule", "table", "fact", "term", "judgment", "event", "answer", "public", "use", "types", "link", "row",
    "when", "where", "not", "and", "or", "of", "for", "by", "attested", "otherwise", "unencoded", "overrides",
    "disapplies", "cites", "source", "sum", "min", "max", "count", "latest", "over", "contradiction",
    "exclusive", "asks", "each", "defined", "due", "on", "is", "because", "within", "case", "expect", "stub",
];

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Where a link in the README goes from the front page.
fn href(to: &str) -> String {
    if is_site(to) {
        "./".into()
    } else if to.starts_with("http://") || to.starts_with("https://") || to.starts_with('#') || to.starts_with("mailto:") {
        to.into()
    } else {
        format!("{}/blob/main/{}", REPO, to.trim_start_matches("./"))
    }
}

fn link(text: &str, to: &str) -> String {
    let h = href(to);
    let out = if h.starts_with("http") && !is_site(&h) { " rel=\"noopener\"" } else { "" };
    format!("<a href=\"{}\"{}>{}</a>", escape(&h), out, text)
}

/// A line of Markdown text: inline code, links and autolinks; the rest escaped.
fn inline(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if c == '`' {
            if let Some(end) = rest[1..].find('`') {
                out += &format!("<code>{}</code>", escape(&rest[1..1 + end]));
                rest = &rest[2 + end..];
                continue;
            }
        } else if c == '[' {
            if let Some(mid) = rest.find("](") {
                if let Some(end) = rest[mid + 2..].find(')') {
                    out += &link(&inline(&rest[1..mid]), &rest[mid + 2..mid + 2 + end]);
                    rest = &rest[mid + 3 + end..];
                    continue;
                }
            }
        } else if c == '<' && (rest[1..].starts_with("http://") || rest[1..].starts_with("https://")) {
            if let Some(end) = rest.find('>') {
                let to = &rest[1..end];
                out += &link(&escape(to), to);
                rest = &rest[end + 1..];
                continue;
            }
        }
        out += &escape(&c.to_string());
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// A line of Bracton, coloured: comments, quoted words, keywords, the names a line concludes or
/// reads, symbols, and numbers, amounts and dates.
fn bracton_line(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    let span = |class: &str, text: &str| format!("<span class=\"{}\">{}</span>", class, escape(text));
    while i < chars.len() {
        let c = chars[i];
        if c == '#' {
            out += &span("com", &chars[i..].iter().collect::<String>());
            break;
        }
        if c == '"' {
            let mut j = i + 1;
            while j < chars.len() {
                if chars[j] == '"' {
                    if chars.get(j + 1) == Some(&'"') { j += 2; continue; }
                    break;
                }
                j += 1;
            }
            let end = (j + 1).min(chars.len());
            out += &span("str", &chars[i..end].iter().collect::<String>());
            i = end;
            continue;
        }
        if c.is_alphabetic() || c == '_' || (c == ':' && chars.get(i + 1).map_or(false, |n| n.is_alphabetic())) {
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') { j += 1; }
            let word: String = chars[i..j].iter().collect();
            let class = if c == ':' { "sym" }
                else if WORDS.contains(&word.as_str()) { "kw" }
                else if chars.get(j) == Some(&'(') { "fn" }
                else { "" };
            out += &if class.is_empty() { escape(&word) } else { span(class, &word) };
            i = j;
            continue;
        }
        if c.is_ascii_digit() || (c == '$' && chars.get(i + 1).map_or(false, |n| n.is_ascii_digit())) {
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_ascii_digit() || matches!(chars[j], ',' | '.' | '-')) { j += 1; }
            while j > i + 1 && matches!(chars[j - 1], ',' | '.' | '-') { j -= 1; }
            out += &span("num", &chars[i..j].iter().collect::<String>());
            i = j;
            continue;
        }
        out += &escape(&c.to_string());
        i += 1;
    }
    out
}

/// A line of what the interpreter writes out (who owes whom, and the proof under it), coloured as the
/// Bracton it comes from: the names a line concludes or reads, amounts and dates, the words of a rule
/// in quotes, the rule's label (`delivery/1`) and who attested a record (`[attested by ...]`) set back.
fn ledger_line(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    let span = |class: &str, text: &str| format!("<span class=\"{}\">{}</span>", class, escape(text));
    let upto = |from: usize, close: char| chars[from + 1..].iter().position(|c| *c == close).map(|p| from + 2 + p).unwrap_or(chars.len());
    while i < chars.len() {
        let c = chars[i];
        if c == '\u{201c}' || c == '"' {
            let end = upto(i, if c == '"' { '"' } else { '\u{201d}' });
            out += &span("str", &chars[i..end].iter().collect::<String>());
            i = end;
            continue;
        }
        if c == '[' {
            let end = upto(i, ']');
            out += &span("src", &chars[i..end].iter().collect::<String>());
            i = end;
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') { j += 1; }
            // a rule's label: its ruleset, a slash, and its name
            if chars.get(j) == Some(&'/') {
                let mut k = j + 1;
                while k < chars.len() && !chars[k].is_whitespace() { k += 1; }
                out += &span("label", &chars[i..k].iter().collect::<String>());
                i = k;
                continue;
            }
            let word: String = chars[i..j].iter().collect();
            let class = if chars.get(j) == Some(&'(') { "fn" } else if matches!(word.as_str(), "owes" | "due") { "kw" } else { "" };
            out += &if class.is_empty() { escape(&word) } else { span(class, &word) };
            i = j;
            continue;
        }
        if c.is_ascii_digit() || (c == '$' && chars.get(i + 1).map_or(false, |n| n.is_ascii_digit())) {
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_ascii_digit() || matches!(chars[j], ',' | '.' | '-')) { j += 1; }
            while j > i + 1 && matches!(chars[j - 1], ',' | '.' | '-') { j -= 1; }
            out += &span("num", &chars[i..j].iter().collect::<String>());
            i = j;
            continue;
        }
        out += &escape(&c.to_string());
        i += 1;
    }
    out
}

/// Text set as HTML, with its tags taken out: escaped, for an attribute.
fn untagged(html: &str) -> String {
    let (mut out, mut inside) = (String::new(), false);
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// Whether a line of Markdown is a link and nothing else.
fn only_link(line: &str) -> bool {
    line.starts_with('[') && line.ends_with(')') && line.matches("](").count() == 1
}

/// The README as HTML, and its lede as text, escaped: the first paragraph after the title is the
/// page's lede, and the ways on are set under it. A paragraph of links, one to a line, keeps its lines.
pub fn readme_html(md: &str, ways: &str) -> (String, String) {
    let mut out = String::new();
    let mut lede = String::new();
    let mut para: Vec<String> = vec![];
    let mut list: Vec<String> = vec![];
    let mut fence: Option<(String, Vec<String>)> = None;
    let mut ledes = 0;
    let flush = |out: &mut String, para: &mut Vec<String>, list: &mut Vec<String>, ledes: &mut usize, lede: &mut String| {
        if !para.is_empty() {
            let text = para.join(" ");
            let only_self = is_site(text.trim().trim_start_matches('<').trim_end_matches('>'));
            if !only_self {
                *ledes += 1;
                let class = if *ledes == 1 { " class=\"lede\"" } else { "" };
                let html = if para.len() > 1 && para.iter().all(|l| only_link(l)) {
                    para.iter().map(|l| inline(l)).collect::<Vec<_>>().join("<br>\n")
                } else {
                    inline(&text)
                };
                *out += &format!("<p{}>{}</p>\n", class, html);
                if *ledes == 1 {
                    *out += ways;
                    *lede = untagged(&html);
                }
            }
            para.clear();
        }
        if !list.is_empty() {
            *out += &format!("<ul>\n{}</ul>\n", list.iter().map(|l| format!("<li>{}</li>\n", inline(l))).collect::<String>());
            list.clear();
        }
    };
    for line in md.lines() {
        if let Some((lang, body)) = fence.as_mut() {
            if line.trim_start().starts_with("```") {
                let (class, code) = match lang.as_str() {
                    "bracton" => ("code bracton", body.iter().map(|l| bracton_line(l)).collect::<Vec<_>>().join("\n")),
                    "" => ("code output", body.iter().map(|l| ledger_line(l)).collect::<Vec<_>>().join("\n")),
                    other => (if other == "sh" { "code shell" } else { "code" }, body.iter().map(|l| escape(l)).collect::<Vec<_>>().join("\n")),
                };
                out += &format!("<pre class=\"{}\"><code>{}</code></pre>\n", class, code);
                fence = None;
            } else {
                body.push(line.to_string());
            }
            continue;
        }
        let t = line.trim();
        if let Some(lang) = t.strip_prefix("```") {
            flush(&mut out, &mut para, &mut list, &mut ledes, &mut lede);
            fence = Some((lang.trim().to_string(), vec![]));
        } else if t.is_empty() {
            flush(&mut out, &mut para, &mut list, &mut ledes, &mut lede);
        } else if let Some(h) = t.strip_prefix('#') {
            flush(&mut out, &mut para, &mut list, &mut ledes, &mut lede);
            let level = 1 + h.chars().take_while(|c| *c == '#').count();
            let text = h.trim_start_matches('#').trim();
            out += &format!("<h{0}>{1}</h{0}>\n", level.min(4), inline(text));
        } else if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            if !para.is_empty() { flush(&mut out, &mut para, &mut list, &mut ledes, &mut lede); }
            list.push(item.to_string());
        } else if !list.is_empty() && line.starts_with("  ") {
            let last = list.len() - 1;
            list[last] = format!("{} {}", list[last], t);
        } else {
            para.push(t.to_string());
        }
    }
    flush(&mut out, &mut para, &mut list, &mut ledes, &mut lede);
    (out, lede)
}

/// The front page: the README, with the ways on to the interleaved edition and to the source, and no
/// bar over it. `favicon`: the icon's address, stamped.
pub fn page(md: &str, favicon_svg: &str, favicon_png: &str) -> String {
    let ways = format!(r#"<nav class="ways" aria-label="Where to go">
  <a class="way" href="irs/">Encode federal tax law</a>
  <a class="way" href="{repo}" rel="noopener">Source on GitHub</a>
</nav>
"#, repo = REPO);
    let (body, lede) = readme_html(md, &ways);
    format!(r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>Bracton</title>
<meta name="description" content="{lede}">
<link rel="icon" href="{svg}" type="image/svg+xml">
<link rel="icon" href="{png}" type="image/png" sizes="32x32">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=IBM+Plex+Mono:ital,wght@0,400;0,600;1,400&family=IBM+Plex+Sans:wght@400;500;600&family=Source+Serif+4:opsz,wght@8..60,400;8..60,600&display=swap">
<script>
  // a link to the edition from before it moved to irs/ (a page, a line of Bracton, a ledger) goes on to it
  if (/^#(p\d|rules\/|text\/|trace\/|example\/|form\/)/.test(location.hash)) location.replace('irs/' + location.hash);
</script>
<style>
  /* Layout: one column of the README, as long as a line reads well; the ways on
     to the edition and the source set under its first paragraph. */
  :root {{
    --desk: #f4f5f7; --panel: #ffffff; --ink: #1b2126; --ink-soft: #5b6670; --line: #d6dbe1;
    --pen: #2748c4;           /* the annotator's ink */
    --sheet: #e3e9fb;         /* a sheet of Bracton */
    --sheet-ink: #1b2126; --sheet-kw: #1c3fb0; --sheet-head: #a84300; --sheet-str: #55606b;
    --wash: #fdf0b4;          /* the highlighter */
    --out-head: #a84300; --out-kw: #1c3fb0; --out-num: #1b2126;   /* the ledger written out, on the page's ground */
    --sans: "IBM Plex Sans", "Helvetica Neue", Arial, sans-serif;
    --mono: "IBM Plex Mono", ui-monospace, Menlo, Consolas, monospace;
    --serif: "Source Serif 4", "Iowan Old Style", Georgia, serif;
  }}
  @media (prefers-color-scheme: dark) {{
    :root {{ --desk: #0e1114; --panel: #171b20; --ink: #e8eaec; --ink-soft: #9ba4ac; --line: #2e353d; --pen: #8ea4ff;
             --out-head: #f0a05a; --out-kw: #8ea4ff; --out-num: #e8eaec; color-scheme: dark; }}
  }}
  html, body {{ margin: 0; }}
  body {{ background: var(--desk); color: var(--ink); font: 16px/1.6 var(--sans); }}
  a {{ color: var(--pen); text-underline-offset: 2px; }}
  a:focus-visible {{ outline: 2px solid var(--pen); outline-offset: 2px; border-radius: 2px; }}

  main {{ max-width: 820px; margin: 0 auto; padding-block: 48px 72px;
          padding-left: max(16px, env(safe-area-inset-left, 0px)); padding-right: max(16px, env(safe-area-inset-right, 0px)); }}
  h1 {{ margin: 0 0 14px; font: 600 clamp(40px, 7vw, 56px)/1.05 var(--serif); letter-spacing: -.01em; }}
  h2, h3, h4 {{ font-family: var(--serif); font-weight: 600; line-height: 1.25; margin: 36px 0 10px; text-wrap: balance; }}
  p {{ margin: 0 0 18px; max-width: 66ch; }}
  p.lede {{ font: 400 21px/1.5 var(--serif); margin-bottom: 26px; text-wrap: pretty; }}
  ul {{ padding-left: 1.3em; max-width: 66ch; }}
  code {{ font: .9em var(--mono); background: var(--panel); border: 1px solid var(--line); border-radius: 3px; padding: 0 4px; }}

  pre.code {{ margin: 0 0 18px; overflow-x: auto; border-radius: 6px; padding: 16px 18px; font: 12.75px/1.6 var(--mono); }}
  pre.code code {{ font: inherit; background: none; border: 0; padding: 0; }}
  pre.bracton {{ background: var(--sheet); color: var(--sheet-ink); border-left: 4px solid var(--pen); }}
  pre.bracton .kw {{ color: var(--sheet-kw); font-weight: 600; }}
  pre.bracton .fn {{ color: var(--sheet-head); font-weight: 600; }}
  pre.bracton .str {{ color: var(--sheet-str); }}
  pre.bracton .com {{ color: var(--sheet-str); font-style: italic; }}
  pre.bracton .sym, pre.bracton .num {{ color: var(--sheet-ink); }}
  pre.output {{ background: var(--panel); border: 1px solid var(--line); color: var(--ink); }}
  pre.output .fn {{ color: var(--out-head); font-weight: 600; }}
  pre.output .kw {{ color: var(--out-kw); font-weight: 600; }}
  pre.output .num {{ color: var(--out-num); }}
  pre.output .str {{ color: var(--ink-soft); font-style: italic; }}
  pre.output .label, pre.output .src {{ color: var(--ink-soft); }}
  pre.shell {{ background: #13161a; color: #e8eaec; }}

  .ways {{ display: flex; flex-wrap: wrap; gap: 8px; margin: -6px 0 30px; }}
  .way {{ display: inline-flex; align-items: center; gap: 4px; height: 32px; box-sizing: border-box; padding: 0 12px;
          border: 1px solid var(--line); border-radius: 16px; background: var(--panel); color: var(--pen);
          font: 500 14px var(--sans); text-decoration: none; }}
  .way::after {{ content: "\2192"; }}
  .way:hover {{ border-color: var(--pen); }}
  @media (max-width: 600px) {{ main {{ padding-top: 32px; }} }}
</style>
</head>
<body>
<main>
{body}</main>
</body>
</html>
"##, svg = favicon_svg, png = favicon_png, lede = lede, body = body)
}

#[cfg(test)]
mod tests {
    #[test]
    // the front page has no bar over it, and the README's lede is its description
    fn readme() {
        let md = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
        let html = super::page(&md, "favicon.svg", "favicon.png");
        assert!(!html.contains("<header"));
        assert!(!html.contains("<meta name=\"description\" content=\"\">"));
    }
}
