//! Markdown, of the little kind the README and the primer are written in, set as HTML: headings,
//! paragraphs, lists (with fenced code inside an item), tables, rules (`---`), fenced code, inline
//! code, bold, and links, `[text](to)` and `<https://...>`.
//!
//! A link to a file of the repository that the site sets as a page of its own (the README, the
//! primer) goes to that page; a link to any other file goes to it on GitHub. A paragraph that only
//! links to the site itself is left out, as the page is that site. Bracton in a fence is coloured
//! as the sheets colour it, and what the interpreter writes out as the ledgers are.

use std::collections::HashSet;

pub const REPO: &str = "https://github.com/bmander/bracton";
/// The site's address, and the one it had before, which still forwards to it: a link to either is a
/// link to the site's front page.
const SITES: &[&str] = &["https://bractonlang.org", "https://bmander.github.io/bracton"];
/// The files of the repository the site sets as pages, and where under the site's top each is.
const PAGES: &[(&str, &str)] = &[("README.md", ""), ("primer.md", "primer/")];

pub fn is_site(to: &str) -> bool {
    let bare = to.trim_end_matches('/');
    SITES.iter().any(|s| bare == *s || bare == s.replacen("https://", "http://", 1))
}

/// The words the sheets colour as keywords: those the editors colour so.
const WORDS: &[&str] = &[
    "public", "contract", "ledger", "case", "use", "rule", "table", "fact", "term", "judgment", "stub",
    "contradiction", "exclusive", "event", "events", "answer", "challenge", "assume", "expect", "unit",
    "types", "link", "document", "row", "source", "cites", "sum", "min", "max", "count", "latest", "marginal", "disapplies",
    "overrides", "defined", "otherwise", "unencoded", "waivable", "answered", "attested", "because",
    "between", "settled", "judged", "within", "undecided", "until", "where", "when", "from", "above", "asks",
    "each", "open", "over", "due", "for", "and", "not", "via", "of", "or", "by", "on", "is", "yes", "no",
];

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Where a link goes from a page `base` below the site's top (`""` for the front page, `"../"` for
/// a page in a folder of its own).
fn href(to: &str, base: &str) -> String {
    let top = if base.is_empty() { "./" } else { base };
    if is_site(to) {
        return top.into();
    }
    // a page of the site, by its full address: the same page, from here
    if let Some(rest) = SITES.iter().find_map(|s| to.strip_prefix(&format!("{}/", s))) {
        return format!("{}{}", base, rest);
    }
    if to.starts_with("http://") || to.starts_with("https://") || to.starts_with('#') || to.starts_with("mailto:") {
        return to.into();
    }
    let to = to.trim_start_matches("./");
    let (path, frag) = to.split_at(to.find('#').unwrap_or(to.len()));
    match PAGES.iter().find(|(file, _)| *file == path) {
        Some((_, "")) => format!("{}{}", top, frag),
        Some((_, page)) => format!("{}{}{}", base, page, frag),
        None => format!("{}/blob/main/{}", REPO, to),
    }
}

fn link(text: &str, to: &str, base: &str) -> String {
    let h = href(to, base);
    let out = if h.starts_with("http") && !is_site(&h) { " rel=\"noopener\"" } else { "" };
    format!("<a href=\"{}\"{}>{}</a>", escape(&h), out, text)
}

/// A line of Markdown text: inline code, bold, links and autolinks; the rest escaped.
fn inline(s: &str, base: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if c == '`' {
            if let Some(end) = rest[1..].find('`') {
                out += &format!("<code>{}</code>", escape(&rest[1..1 + end]));
                rest = &rest[2 + end..];
                continue;
            }
        } else if rest.starts_with("**") {
            if let Some(end) = rest[2..].find("**") {
                out += &format!("<strong>{}</strong>", inline(&rest[2..2 + end], base));
                rest = &rest[4 + end..];
                continue;
            }
        } else if c == '[' {
            if let Some(mid) = rest.find("](") {
                if let Some(end) = rest[mid + 2..].find(')') {
                    out += &link(&inline(&rest[1..mid], base), &rest[mid + 2..mid + 2 + end], base);
                    rest = &rest[mid + 3 + end..];
                    continue;
                }
            }
        } else if c == '<' && (rest[1..].starts_with("http://") || rest[1..].starts_with("https://")) {
            if let Some(end) = rest.find('>') {
                let to = &rest[1..end];
                out += &link(&escape(to), to, base);
                rest = &rest[end + 1..];
                continue;
            }
        }
        out += &escape(&c.to_string());
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// A line of Bracton, coloured: comments, quoted words, keywords (but not as part of a file's name,
/// `use scratch.contract`), the names a line concludes or reads, symbols, and numbers, amounts and dates.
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
                else if WORDS.contains(&word.as_str()) && !(i > 0 && chars[i - 1] == '.') { "kw" }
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

/// A fence, set as a block: Bracton, what the interpreter writes out (a fence with no language), a
/// session at the terminal (`console`: the commands after `$`, and what they write out), a shell
/// script, or anything else as it is.
fn code(lang: &str, body: &[String]) -> String {
    let lines = |f: &dyn Fn(&str) -> String| body.iter().map(|l| f(l)).collect::<Vec<_>>().join("\n");
    let (class, code) = match lang {
        "bracton" => ("code bracton", lines(&bracton_line)),
        "" => ("code output", lines(&ledger_line)),
        "console" => ("code output console", lines(&|l: &str| match l.strip_prefix("$ ") {
            Some(cmd) => format!("<span class=\"prompt\">$ </span><span class=\"cmd\">{}</span>", escape(cmd)),
            None => ledger_line(l),
        })),
        "sh" | "shell" | "bash" => ("code shell", lines(&escape)),
        _ => ("code output", lines(&escape)),
    };
    format!("<pre class=\"{}\"><code>{}</code></pre>\n", class, code)
}

/// Text set as HTML, with its tags taken out: escaped, for an attribute.
pub fn untagged(html: &str) -> String {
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

/// A heading's address in the page, as GitHub makes it, so that a link to a heading of the file
/// on GitHub is a link to it here too: lower case, the spaces hyphens, punctuation taken out.
fn slug(text: &str) -> String {
    text.chars().flat_map(|c| c.to_lowercase()).filter_map(|c| match c {
        ' ' => Some('-'),
        c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
        _ => None,
    }).collect()
}

/// The cells of a row of a table.
fn cells(line: &str) -> Vec<&str> {
    let row = line.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let row = row.strip_suffix('|').unwrap_or(row);
    let (mut out, mut from, mut quoted) = (vec![], 0, false);
    for (i, c) in row.char_indices() {
        match c {
            '`' => quoted = !quoted,
            '|' if !quoted => { out.push(row[from..i].trim()); from = i + 1; }
            _ => {}
        }
    }
    out.push(row[from..].trim());
    out
}

/// A heading of the document, as the page sets it.
pub struct Head {
    pub level: usize,
    pub id: String,
    pub html: String,
}

/// A document set as HTML.
pub struct Doc {
    /// From the title to its first paragraph, the lede, which the page may set something under.
    pub top: String,
    /// The rest.
    pub body: String,
    /// The title, as text, escaped.
    pub title: String,
    /// The lede, as text, escaped.
    pub lede: String,
    /// The headings under the title.
    pub heads: Vec<Head>,
}

#[derive(Default)]
struct Item {
    text: Vec<String>,
    blocks: String,
}

#[derive(Default)]
struct Set<'a> {
    base: &'a str,
    out: String,
    para: Vec<String>,
    list: Vec<Item>,
    table: Vec<String>,
    lede: Option<(usize, String)>,
    title: String,
    heads: Vec<Head>,
    ids: HashSet<String>,
}

impl Set<'_> {
    fn para(&mut self) {
        if self.para.is_empty() {
            return;
        }
        let text = self.para.join(" ");
        if !is_site(text.trim().trim_start_matches('<').trim_end_matches('>')) {
            let html = if self.para.len() > 1 && self.para.iter().all(|l| only_link(l)) {
                self.para.iter().map(|l| inline(l, self.base)).collect::<Vec<_>>().join("<br>\n")
            } else {
                inline(&text, self.base)
            };
            let first = self.lede.is_none();
            self.out += &format!("<p{}>{}</p>\n", if first { " class=\"lede\"" } else { "" }, html);
            if first {
                self.lede = Some((self.out.len(), untagged(&html)));
            }
        }
        self.para.clear();
    }

    fn list(&mut self) {
        if self.list.is_empty() {
            return;
        }
        self.out += "<ul>\n";
        for item in std::mem::take(&mut self.list) {
            self.out += &format!("<li>{}{}</li>\n", inline(&item.text.join(" "), self.base),
                if item.blocks.is_empty() { String::new() } else { format!("\n{}", item.blocks) });
        }
        self.out += "</ul>\n";
    }

    fn table(&mut self) {
        if self.table.is_empty() {
            return;
        }
        let rows = std::mem::take(&mut self.table);
        let rule = |l: &str| l.contains('-') && l.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
        let (head, body) = if rows.len() > 1 && rule(&rows[1]) { (&rows[..1], &rows[2..]) } else { (&rows[..0], &rows[..]) };
        let row = |l: &str, tag: &str| format!("<tr>{}</tr>\n",
            cells(l).iter().map(|c| format!("<{0}>{1}</{0}>", tag, inline(c, self.base))).collect::<String>());
        self.out += "<div class=\"table\"><table>\n";
        if let Some(h) = head.first() {
            self.out += &format!("<thead>\n{}</thead>\n", row(h, "th"));
        }
        self.out += &format!("<tbody>\n{}</tbody>\n</table></div>\n", body.iter().map(|l| row(l, "td")).collect::<String>());
    }

    fn all(&mut self) {
        self.para();
        self.list();
        self.table();
    }

    fn heading(&mut self, level: usize, text: &str) {
        let html = inline(text, self.base);
        if self.title.is_empty() && level == 1 {
            self.title = untagged(&html);
            self.out += &format!("<h1>{}</h1>\n", html);
            return;
        }
        let base = slug(&text.replace('`', ""));
        let mut id = base.clone();
        for n in 1.. {
            if self.ids.insert(id.clone()) {
                break;
            }
            id = format!("{}-{}", base, n);
        }
        self.out += &format!("<h{0} id=\"{1}\">{2}<a class=\"anchor\" href=\"#{1}\" aria-label=\"Link to this section\">#</a></h{0}>\n",
            level, escape(&id), html);
        self.heads.push(Head { level, id, html });
    }
}

/// A document set as HTML, for a page `base` below the site's top (`""` for the front page, `"../"`
/// for a page in a folder of its own). A document with more than one heading at the top level (the
/// primer's title, and its parts) is set with all but the first a level further down, so that the
/// page has one title.
pub fn render(md: &str, base: &str) -> Doc {
    let mut fenced = false;
    let tops = md.lines().filter(|l| {
        if l.trim_start().starts_with("```") { fenced = !fenced; }
        !fenced && l.starts_with("# ")
    }).count();
    let down = if tops > 1 { 1 } else { 0 };

    let mut s = Set { base, ..Default::default() };
    // a fence: its language, how far it is indented, and its lines
    let mut fence: Option<(String, usize, Vec<String>)> = None;
    for line in md.lines() {
        let indent = line.len() - line.trim_start().len();
        if let Some((lang, at, body)) = fence.as_mut() {
            if line.trim_start().starts_with("```") {
                let html = code(lang, body);
                match s.list.last_mut() {
                    Some(item) if *at > 0 => item.blocks += &html,
                    _ => s.out += &html,
                }
                fence = None;
            } else {
                let cut = line.char_indices().take_while(|(i, c)| *i < *at && *c == ' ').count();
                body.push(line[cut..].to_string());
            }
            continue;
        }
        let t = line.trim();
        if let Some(lang) = t.strip_prefix("```") {
            if indent > 0 && !s.list.is_empty() {
                s.para();
                s.table();
            } else {
                s.all();
            }
            fence = Some((lang.trim().to_string(), indent, vec![]));
        } else if t.is_empty() {
            s.para();
            s.table();
        } else if t.starts_with('|') {
            s.para();
            s.list();
            s.table.push(t.to_string());
        } else if t == "---" && indent == 0 {
            s.all();
            s.out += "<hr>\n";
        } else if let Some(h) = t.strip_prefix('#').filter(|h| indent == 0 && (h.starts_with(' ') || h.starts_with('#'))) {
            s.all();
            let level = 1 + h.chars().take_while(|c| *c == '#').count();
            let level = if s.title.is_empty() { level } else { level + down };
            s.heading(level.min(6), h.trim_start_matches('#').trim());
        } else if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).filter(|_| indent < 2) {
            s.para();
            s.table();
            s.list.push(Item { text: vec![item.to_string()], ..Default::default() });
        } else if indent >= 2 && !s.list.is_empty() {
            s.list.last_mut().unwrap().text.push(t.to_string());
        } else {
            s.list();
            s.table();
            s.para.push(t.to_string());
        }
    }
    s.all();
    let (at, lede) = s.lede.take().unwrap_or((s.out.len(), String::new()));
    Doc { top: s.out[..at].to_string(), body: s.out[at..].to_string(), title: s.title, lede, heads: s.heads }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // links to the pages the site sets go to them, from the front page and from one below it
    fn links() {
        assert_eq!(href("primer.md", ""), "primer/");
        assert_eq!(href("primer.md#step-3", ""), "primer/#step-3");
        assert_eq!(href("README.md", "../"), "../");
        assert_eq!(href("https://bractonlang.org/", "../"), "../");
        assert_eq!(href("docs/overview.md#x", "../"), format!("{}/blob/main/docs/overview.md#x", REPO));
    }

    #[test]
    fn headings() {
        assert_eq!(slug("Step 6. Exceptions that replace: overrides"), "step-6-exceptions-that-replace-overrides");
        let doc = render("# T\n\nLede.\n\n# Part\n\n## A `b`\n\n## A b\n", "");
        let ids: Vec<(usize, &str)> = doc.heads.iter().map(|h| (h.level, h.id.as_str())).collect();
        assert_eq!(ids, [(2, "part"), (3, "a-b"), (3, "a-b-1")]);
        assert_eq!(doc.title, "T");
        assert_eq!(doc.lede, "Lede.");
    }

    #[test]
    // a table, bold, and a fence inside a list item
    fn blocks() {
        let doc = render("# T\n\n| a | `b|c` |\n|---|---|\n| **x** | y |\n\n- one\n  more\n\n  ```\n  out\n  ```\n\n- two\n", "");
        let html = doc.top + &doc.body;
        assert!(html.contains("<th>a</th><th><code>b|c</code></th>"));
        assert!(html.contains("<td><strong>x</strong></td>"));
        assert!(html.contains("<li>one more\n<pre class=\"code output\"><code>out</code></pre>\n</li>\n<li>two</li>"));
        assert_eq!(html.matches("<ul>").count(), 1);
    }
}
