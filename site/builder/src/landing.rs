//! The site's pages of prose: the front page, the repository's README set as a page, with the ways
//! on to the interleaved edition of Title 26 (`irs/`) and to the source on GitHub; and the primer
//! on the language (`primer/`), set from `primer.md` with its contents at the top. Both are set by
//! `markdown`, and share a sheet of styles.

use crate::markdown::{self, Doc, REPO};

/// The styles of a page of prose: one column, as long as a line reads well.
const STYLE: &str = r#"
  :root {
    --desk: #f4f5f7; --panel: #ffffff; --ink: #1b2126; --ink-soft: #5b6670; --line: #d6dbe1;
    --pen: #2748c4;           /* the annotator's ink */
    --sheet: #e3e9fb;         /* a sheet of Bracton */
    --sheet-ink: #1b2126; --sheet-kw: #1c3fb0; --sheet-head: #a84300; --sheet-str: #55606b;
    --wash: #fdf0b4;          /* the highlighter */
    --out-head: #a84300; --out-kw: #1c3fb0; --out-num: #1b2126;   /* the ledger written out, on the page's ground */
    --sans: "IBM Plex Sans", "Helvetica Neue", Arial, sans-serif;
    --mono: "IBM Plex Mono", ui-monospace, Menlo, Consolas, monospace;
    --serif: "Source Serif 4", "Iowan Old Style", Georgia, serif;
  }
  @media (prefers-color-scheme: dark) {
    :root { --desk: #0e1114; --panel: #171b20; --ink: #e8eaec; --ink-soft: #9ba4ac; --line: #2e353d; --pen: #8ea4ff;
             --out-head: #f0a05a; --out-kw: #8ea4ff; --out-num: #e8eaec; color-scheme: dark; }
  }
  html, body { margin: 0; }
  body { background: var(--desk); color: var(--ink); font: 16px/1.6 var(--sans); }
  a { color: var(--pen); text-underline-offset: 2px; }
  a:focus-visible { outline: 2px solid var(--pen); outline-offset: 2px; border-radius: 2px; }

  main { max-width: 820px; margin: 0 auto; padding-block: 48px 72px;
          padding-left: max(16px, env(safe-area-inset-left, 0px)); padding-right: max(16px, env(safe-area-inset-right, 0px)); }
  h1 { margin: 0 0 14px; font: 600 clamp(40px, 7vw, 56px)/1.05 var(--serif); letter-spacing: -.01em; text-wrap: balance; }
  h2, h3, h4, h5, h6 { font-family: var(--serif); font-weight: 600; line-height: 1.25; margin: 36px 0 10px; text-wrap: balance; scroll-margin-top: 16px; }
  .anchor { margin-left: .4em; color: var(--ink-soft); text-decoration: none; font-weight: 400; opacity: 0; }
  :is(h2, h3, h4, h5, h6):hover .anchor, .anchor:focus-visible { opacity: 1; }
  p { margin: 0 0 18px; max-width: 66ch; }
  p.lede { font: 400 21px/1.5 var(--serif); margin-bottom: 26px; text-wrap: pretty; }
  ul { padding-left: 1.3em; max-width: 66ch; }
  li { margin-bottom: 4px; }
  li > pre.code { margin: 10px 0 12px; }
  hr { border: 0; border-top: 1px solid var(--line); margin: 36px 0; }
  code { font: .9em var(--mono); background: var(--panel); border: 1px solid var(--line); border-radius: 3px; padding: 0 4px; }
  strong code { font-weight: 600; }

  pre.code { margin: 0 0 18px; overflow-x: auto; border-radius: 6px; padding: 16px 18px; font: 12.75px/1.6 var(--mono); }
  pre.code code { font: inherit; background: none; border: 0; padding: 0; }
  pre.bracton { background: var(--sheet); color: var(--sheet-ink); }
  pre.bracton .kw { color: var(--sheet-kw); font-weight: 600; }
  pre.bracton .fn { color: var(--sheet-head); font-weight: 600; }
  pre.bracton .str { color: var(--sheet-str); }
  pre.bracton .com { color: var(--sheet-str); font-style: italic; }
  pre.bracton .sym, pre.bracton .num { color: var(--sheet-ink); }
  pre.output { background: var(--panel); border: 1px solid var(--line); color: var(--ink); }
  pre.output .fn { color: var(--out-head); font-weight: 600; }
  pre.output .kw { color: var(--out-kw); font-weight: 600; }
  pre.output .num { color: var(--out-num); }
  pre.output .str { color: var(--ink-soft); font-style: italic; }
  pre.output .label, pre.output .src { color: var(--ink-soft); }
  pre.console .prompt { color: var(--ink-soft); user-select: none; }
  pre.console .cmd { font-weight: 600; }
  pre.shell { background: #13161a; color: #e8eaec; }

  .table { overflow-x: auto; margin: 0 0 18px; }
  table { border-collapse: collapse; font-size: 14px; line-height: 1.5; }
  th, td { text-align: left; vertical-align: top; padding: 6px 12px 6px 0; border-bottom: 1px solid var(--line); }
  th { font-weight: 600; border-bottom-color: var(--ink-soft); }
  td:first-child code { white-space: nowrap; }

  .ways { display: flex; flex-wrap: wrap; gap: 8px; margin: -6px 0 30px; }
  .way { display: inline-flex; align-items: center; gap: 4px; height: 32px; box-sizing: border-box; padding: 0 12px;
          border: 1px solid var(--line); border-radius: 16px; background: var(--panel); color: var(--pen);
          font: 500 14px var(--sans); text-decoration: none; }
  .way::after { content: "\2192"; }
  .way:hover { border-color: var(--pen); }
  .way-menu { position: relative; }
  .way-menu > summary { list-style: none; cursor: pointer; user-select: none; }
  .way-menu > summary::-webkit-details-marker { display: none; }
  .way-menu > summary::after { content: "\25BE"; font-size: 11px; margin-left: 2px; transition: transform .12s; }
  .way-menu[open] > summary { border-color: var(--pen); }
  .way-menu[open] > summary::after { transform: rotate(180deg); }
  .way-drop { position: absolute; top: calc(100% + 6px); left: 0; z-index: 10; min-width: 240px; padding: 6px;
              border: 1px solid var(--line); border-radius: 10px; background: var(--panel);
              box-shadow: 0 8px 24px rgba(0, 0, 0, .14); }
  .way-group { margin: 8px 10px 3px; padding-top: 6px; border-top: 1px solid var(--line);
               font: 600 11px var(--sans); letter-spacing: .07em; text-transform: uppercase; color: var(--ink-soft); }
  .way-group:first-child { margin-top: 2px; padding-top: 0; border-top: 0; }
  .way-drop a { display: flex; justify-content: space-between; align-items: baseline; gap: 14px;
                padding: 6px 10px; border-radius: 6px; font: 500 14px var(--sans); color: var(--pen);
                text-decoration: none; white-space: nowrap; }
  .way-drop a:hover, .way-drop a:focus-visible { background: var(--desk); }
  .way-drop a span { color: var(--ink-soft); font-size: 12.5px; font-weight: 400; }

  .crumb { margin: 0 0 18px; font: 500 14px var(--sans); }
  .crumb a { text-decoration: none; }
  .crumb a::before { content: "\2190\00a0"; }
  .toc { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 18px 22px 8px; margin: 0 0 36px; }
  .toc-title { margin: 0 0 8px; font: 600 13px var(--sans); letter-spacing: .06em; text-transform: uppercase; color: var(--ink-soft); }
  .toc ul { list-style: none; padding: 0; margin: 0; max-width: none; }
  .toc > ul { display: grid; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)); gap: 0 32px; }
  .toc > ul > li { margin-bottom: 12px; }
  .toc > ul > li > a { font: 600 16px/1.4 var(--serif); }
  .toc li li { margin: 0; font-size: 14.5px; line-height: 1.45; padding: 2px 0; }
  .toc a { text-decoration: none; }
  .toc a:hover { text-decoration: underline; }
  .toc ul ul { margin-top: 4px; }
  @media (max-width: 600px) { main { padding-top: 32px; } }
"#;

/// A state or county tax code edition listed in the "Encode tax law" dropdown.
pub struct EditionLink {
    pub path: String,  // e.g. "state/wa/" or "county/king/"
    pub title: String, // e.g. "Washington" or "King County"
    pub note: String,  // e.g. "Titles 82, 82A, 83 & 84 RCW" or "Titles 4 & 4A KCC"
}

/// The "Encode tax law" dropdown menu, grouped into Federal, State, and County editions.
fn encode_menu(prefix: &str, states: &[EditionLink], counties: &[EditionLink]) -> String {
    let mut items = format!(
        "    <p class=\"way-group\">Federal</p>\n    <a role=\"menuitem\" href=\"{prefix}irs/\">Internal Revenue Code <span>Title 26</span></a>\n",
        prefix = prefix
    );
    if !states.is_empty() {
        items.push_str("    <p class=\"way-group\">State</p>\n");
        for s in states {
            items.push_str(&format!(
                "    <a role=\"menuitem\" href=\"{prefix}{path}\">{title} <span>{note}</span></a>\n",
                prefix = prefix,
                path = markdown::escape(&s.path),
                title = markdown::escape(&s.title),
                note = markdown::escape(&s.note),
            ));
        }
    }
    if !counties.is_empty() {
        items.push_str("    <p class=\"way-group\">County</p>\n");
        for c in counties {
            items.push_str(&format!(
                "    <a role=\"menuitem\" href=\"{prefix}{path}\">{title} <span>{note}</span></a>\n",
                prefix = prefix,
                path = markdown::escape(&c.path),
                title = markdown::escape(&c.title),
                note = markdown::escape(&c.note),
            ));
        }
    }
    format!(
        "  <details class=\"way-menu\">\n    <summary class=\"way\">Encode tax law</summary>\n    <div class=\"way-drop\" role=\"menu\">\n{}    </div>\n  </details>",
        items
    )
}

/// A page of prose: its title, its description, the icon's addresses (stamped), a script to run
/// first, and what is in it.
fn page(title: &str, description: &str, favicon_svg: &str, favicon_png: &str, script: &str, main: &str) -> String {
    let close_menu = r#"<script>
  document.addEventListener('click', e => {
    for (const m of document.querySelectorAll('details.way-menu[open]')) if (!m.contains(e.target)) m.open = false;
  });
  document.addEventListener('keydown', e => {
    if (e.key === 'Escape') for (const m of document.querySelectorAll('details.way-menu[open]')) m.open = false;
  });
</script>"#;
    format!(r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>{title}</title>
<meta name="description" content="{description}">
<meta property="og:site_name" content="Bracton">
<meta property="og:type" content="website">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{description}">
<meta property="og:image" content="https://bractonlang.org/og.jpg">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="{svg}" type="image/svg+xml">
<link rel="icon" href="{png}" type="image/png" sizes="32x32">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=IBM+Plex+Mono:ital,wght@0,400;0,600;1,400&family=IBM+Plex+Sans:wght@400;500;600&family=Source+Serif+4:opsz,wght@8..60,400;8..60,600&display=swap">
{script}<style>{style}</style>
</head>
<body>
<main>
{main}</main>
{close_menu}
</body>
</html>
"##, title = title, description = description, svg = favicon_svg, png = favicon_png, script = script, style = STYLE, main = main, close_menu = close_menu)
}

/// The front page: the README, with the ways on to the interleaved editions and to the source, and
/// no bar over it. `favicon`: the icon's address, stamped.
pub fn front(md: &str, favicon_svg: &str, favicon_png: &str, states: &[EditionLink], counties: &[EditionLink]) -> String {
    let ways = format!(r#"<nav class="ways" aria-label="Where to go">
{menu}
  <a class="way" href="primer/">Learn the language</a>
  <a class="way" href="{repo}" rel="noopener">Source on GitHub</a>
</nav>
"#, menu = encode_menu("", states, counties), repo = REPO);
    let doc = markdown::render(md, "");
    let script = r#"<script>
  // a link to the edition from before it moved to irs/ (a page, a line of Bracton, a ledger) goes on to it
  if (/^#(p\d|rules\/|text\/|trace\/|example\/|form\/)/.test(location.hash)) location.replace('irs/' + location.hash);
</script>
"#;
    page("Bracton", &doc.lede, favicon_svg, favicon_png, script, &format!("{}{}{}", doc.top, ways, doc.body))
}

/// The contents of a document: its headings two levels under the title, the second inside the first.
fn contents(doc: &Doc) -> String {
    let top = doc.heads.iter().map(|h| h.level).min().unwrap_or(2);
    let mut groups: Vec<(String, Vec<String>)> = vec![];
    for h in doc.heads.iter().filter(|h| h.level <= top + 1) {
        let a = format!("<a href=\"#{}\">{}</a>", markdown::escape(&h.id), h.html);
        match groups.last_mut() {
            Some((_, under)) if h.level > top => under.push(a),
            _ => groups.push((a, vec![])),
        }
    }
    let items: String = groups.iter().map(|(a, under)| if under.is_empty() {
        format!("<li>{}</li>\n", a)
    } else {
        format!("<li>{}\n<ul>\n{}</ul>\n</li>\n", a, under.iter().map(|u| format!("<li>{}</li>\n", u)).collect::<String>())
    }).collect();
    format!("<nav class=\"toc\" aria-label=\"Contents\">\n<p class=\"toc-title\">Contents</p>\n<ul>\n{}</ul>\n</nav>\n", items)
}

/// The primer, under `primer/`: set from `primer.md` as it is when the site is built, with its
/// contents at the top, under the lede.
pub fn primer(md: &str, favicon_svg: &str, favicon_png: &str, states: &[EditionLink], counties: &[EditionLink]) -> String {
    let doc = markdown::render(md, "../");
    let ways = format!(r#"<nav class="ways" aria-label="Where to go">
{menu}
  <a class="way" href="{repo}/blob/main/primer.md" rel="noopener">This primer on GitHub</a>
</nav>
"#, menu = encode_menu("../", states, counties), repo = REPO);
    let main = format!("<p class=\"crumb\"><a href=\"../\">Bracton</a></p>\n{}{}{}{}", doc.top, ways, contents(&doc), doc.body);
    page(&format!("{} · Bracton", doc.title), &doc.lede, favicon_svg, favicon_png, "", &main)
}

#[cfg(test)]
mod tests {
    use super::EditionLink;

    fn read(name: &str) -> String {
        std::fs::read_to_string(format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), name)).unwrap()
    }

    fn wa() -> Vec<EditionLink> {
        vec![EditionLink { path: "state/wa/".into(), title: "Washington".into(), note: "Titles 82, 82A, 83 & 84 RCW".into() }]
    }

    fn king() -> Vec<EditionLink> {
        vec![EditionLink { path: "county/king/".into(), title: "King County".into(), note: "Titles 4 & 4A KCC".into() }]
    }

    #[test]
    // the front page has no bar over it, the README's lede is its description, and the dropdown
    // offers federal, state, and county editions
    fn readme() {
        let html = super::front(&read("README.md"), "favicon.svg", "favicon.png", &wa(), &king());
        assert!(!html.contains("<header"));
        assert!(!html.contains("<meta name=\"description\" content=\"\">"));
        assert!(html.contains("<summary class=\"way\">Encode tax law</summary>"));
        assert!(html.contains(">Federal<") && html.contains("href=\"irs/\""));
        assert!(html.contains(">State<") && html.contains("href=\"state/wa/\""));
        assert!(html.contains(">County<") && html.contains("href=\"county/king/\""));
    }

    #[test]
    // the primer has its contents at the top, every link within it goes to a heading it has, and
    // no Markdown is left unset
    fn primer() {
        let html = super::primer(&read("primer.md"), "../favicon.svg", "../favicon.png", &wa(), &king());
        assert!(!html.contains("<meta name=\"description\" content=\"\">"));
        assert!(html.contains("<summary class=\"way\">Encode tax law</summary>"));
        assert!(html.contains("href=\"../irs/\"") && html.contains("href=\"../state/wa/\"") && html.contains("href=\"../county/king/\""));
        let toc = html.find("class=\"toc\"").expect("contents");
        assert!(toc < html.find("<h2").unwrap());
        let ids: Vec<&str> = html.split(" id=\"").skip(1).map(|s| &s[..s.find('"').unwrap()]).collect();
        for to in html.split("href=\"#").skip(1).map(|s| &s[..s.find('"').unwrap()]) {
            assert!(ids.contains(&to), "a link to #{} and no heading there", to);
        }
        assert!(html.contains("href=\"#step-1-hello-world\""));
        assert!(html.contains("href=\"#contradictions\""));
        let text = crate::markdown::untagged(&html);
        assert!(!text.contains("**") && !text.contains("```") && !text.contains("|---"));
    }
}
