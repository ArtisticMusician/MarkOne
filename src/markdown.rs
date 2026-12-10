//! Pure-Rust GitHub-Flavored Markdown renderer, document statistics,
//! keyword density checker, and standalone HTML exporter.

use std::fmt::Write as _;

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentStats {
    pub paragraphs: usize,
    pub sentences: usize,
    pub words: usize,
    pub chars_with_spaces: usize,
    pub chars_no_spaces: usize,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub struct SelectionDensity {
    pub preview: String,
    pub occurrences: usize,
    pub percentage: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    None,
    Left,
    Center,
    Right,
}

#[allow(dead_code)]
pub fn compute_stats(text: &str) -> DocumentStats {
    let paragraphs = text
        .split("\n\n")
        .filter(|p| !p.trim().is_empty())
        .count();
    let sentences = text
        .split(['.', '!', '?'])
        .filter(|s| !s.trim().is_empty())
        .count();
    let words = if text.trim().is_empty() {
        0
    } else {
        text.split_whitespace().count()
    };
    let chars_with_spaces = text.chars().count();
    let chars_no_spaces = text.chars().filter(|c| !c.is_whitespace()).count();

    DocumentStats {
        paragraphs,
        sentences,
        words,
        chars_with_spaces,
        chars_no_spaces,
    }
}

#[allow(dead_code)]
pub fn compute_selection_density(text: &str, selected: &str) -> Option<SelectionDensity> {
    let sel = selected.trim();
    if sel.is_empty() {
        return None;
    }
    let total_words = text.split_whitespace().count();
    let lower_text = text.to_lowercase();
    let lower_sel = sel.to_lowercase();
    let mut occurrences = 0usize;
    let mut pos = 0usize;
    while let Some(idx) = lower_text[pos..].find(&lower_sel) {
        occurrences += 1;
        pos += idx + 1;
    }
    let sel_words = sel.split_whitespace().count().max(1);
    let percentage = if total_words > 0 {
        ((sel_words * occurrences) as f64 / total_words as f64) * 100.0
    } else {
        0.0
    };
    let preview = if sel.chars().count() > 20 {
        format!("{}...", sel.chars().take(20).collect::<String>())
    } else {
        sel.to_string()
    };
    Some(SelectionDensity {
        preview,
        occurrences,
        percentage,
    })
}

pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn is_hr(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.len() < 3 {
        return false;
    }
    let chars: Vec<char> = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() < 3 {
        return false;
    }
    let first = chars[0];
    matches!(first, '-' | '*' | '_') && chars.iter().all(|&c| c == first)
}

fn parse_heading(line: &str) -> Option<(u8, &str)> {
    let trimmed = line.trim_start();
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = &trimmed[hashes..];
        if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
            return Some((hashes as u8, rest.trim()));
        }
    }
    None
}

fn parse_unordered_item(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return Some(rest);
        }
    }
    None
}

fn parse_ordered_item(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 {
        let rest = &trimmed[digits..];
        if let Some(after) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(after);
        }
    }
    None
}

fn split_table_row(line: &str) -> Vec<String> {
    let mut s = line.trim();
    if let Some(stripped) = s.strip_prefix('|') {
        s = stripped;
    }
    if let Some(stripped) = s.strip_suffix('|') {
        s = stripped;
    }
    s.split('|').map(|c| c.trim().to_string()).collect()
}

fn parse_table_separator(line: &str) -> Option<Vec<Align>> {
    if !line.contains('|') && !line.contains('-') {
        return None;
    }
    let cells = split_table_row(line);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for cell in cells {
        let c = cell.trim();
        if c.is_empty() {
            return None;
        }
        let left = c.starts_with(':');
        let right = c.ends_with(':');
        let core = c.trim_start_matches(':').trim_end_matches(':');
        if core.is_empty() || !core.chars().all(|ch| ch == '-') {
            return None;
        }
        aligns.push(match (left, right) {
            (true, true) => Align::Center,
            (true, false) => Align::Left,
            (false, true) => Align::Right,
            (false, false) => Align::None,
        });
    }
    Some(aligns)
}

fn align_attr(align: Align) -> &'static str {
    match align {
        Align::None => "",
        Align::Left => " style=\"text-align:left\"",
        Align::Center => " style=\"text-align:center\"",
        Align::Right => " style=\"text-align:right\"",
    }
}

fn try_safe_inline_html(s: &str) -> Option<(&str, usize)> {
    let lower = s.to_ascii_lowercase();
    for tag in ["<br>", "<br/>", "<br />", "</span>", "</mark>", "</div>"] {
        if lower.starts_with(tag) {
            return Some((&s[..tag.len()], tag.len()));
        }
    }
    for prefix in ["<span ", "<mark ", "<div "] {
        if lower.starts_with(prefix) {
            if let Some(end) = s.find('>') {
                let inner = &lower[..end];
                if !inner.contains("on") && !inner.contains("javascript:") {
                    return Some((&s[..=end], end + 1));
                }
            }
        }
    }
    None
}

pub fn render_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let bytes = text.as_bytes();

    while i < text.len() {
        let rest = &text[i..];

        // Safe inline HTML passthrough (color/highlight/bg spans & <br>)
        if bytes[i] == b'<' {
            if let Some((raw, len)) = try_safe_inline_html(rest) {
                out.push_str(raw);
                i += len;
                continue;
            }
        }

        // Inline code
        if bytes[i] == b'`' {
            if let Some(end) = rest[1..].find('`') {
                out.push_str("<code>");
                out.push_str(&escape_html(&rest[1..1 + end]));
                out.push_str("</code>");
                i += end + 2;
                continue;
            }
        }

        // Image ![alt](url)
        if rest.starts_with("![") {
            if let Some(close_bracket) = rest[2..].find(']') {
                let after_bracket = &rest[2 + close_bracket + 1..];
                if after_bracket.starts_with('(') {
                    if let Some(close_paren) = after_bracket[1..].find(')') {
                        let alt = &rest[2..2 + close_bracket];
                        let url = &after_bracket[1..1 + close_paren];
                        let _ = write!(
                            out,
                            "<img src=\"{}\" alt=\"{}\">",
                            escape_html(url.trim()),
                            escape_html(alt)
                        );
                        i += 2 + close_bracket + 1 + 1 + close_paren + 1;
                        continue;
                    }
                }
            }
        }

        // Link [label](url)
        if bytes[i] == b'[' {
            if let Some(close_bracket) = rest[1..].find(']') {
                let after_bracket = &rest[1 + close_bracket + 1..];
                if after_bracket.starts_with('(') {
                    if let Some(close_paren) = after_bracket[1..].find(')') {
                        let label = &rest[1..1 + close_bracket];
                        let url = &after_bracket[1..1 + close_paren];
                        let _ = write!(
                            out,
                            "<a href=\"{}\">{}</a>",
                            escape_html(url.trim()),
                            render_inline(label)
                        );
                        i += 1 + close_bracket + 1 + 1 + close_paren + 1;
                        continue;
                    }
                }
            }
        }

        // Bold **...** or __...__
        if rest.starts_with("**") || rest.starts_with("__") {
            let marker = &rest[..2];
            if let Some(end) = rest[2..].find(marker) {
                if end > 0 {
                    out.push_str("<strong>");
                    out.push_str(&render_inline(&rest[2..2 + end]));
                    out.push_str("</strong>");
                    i += end + 4;
                    continue;
                }
            }
        }

        // Strikethrough ~~...~~
        if rest.starts_with("~~") {
            if let Some(end) = rest[2..].find("~~") {
                if end > 0 {
                    out.push_str("<del>");
                    out.push_str(&render_inline(&rest[2..2 + end]));
                    out.push_str("</del>");
                    i += end + 4;
                    continue;
                }
            }
        }

        // Italic *...* or _..._
        if bytes[i] == b'*' || bytes[i] == b'_' {
            let marker = &rest[..1];
            if let Some(end) = rest[1..].find(marker) {
                if end > 0 && !rest[1..].starts_with(' ') {
                    out.push_str("<em>");
                    out.push_str(&render_inline(&rest[1..1 + end]));
                    out.push_str("</em>");
                    i += end + 2;
                    continue;
                }
            }
        }

        let ch = rest.chars().next().unwrap();
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
        i += ch.len_utf8();
    }

    out
}

pub fn markdown_to_html(md: &str) -> String {
    let normalized = md.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut out = String::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block
        if trimmed.starts_with("```") {
            let lang = trimmed.trim_start_matches('`').trim();
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1; // consume closing ```
            }
            if lang.is_empty() {
                out.push_str("<pre><code>");
            } else {
                let _ = write!(out, "<pre><code class=\"language-{}\">", escape_html(lang));
            }
            out.push_str(&escape_html(&code_lines.join("\n")));
            out.push_str("</code></pre>\n");
            continue;
        }

        // Horizontal rule
        if is_hr(line) {
            out.push_str("<hr>\n");
            i += 1;
            continue;
        }

        // ATX Heading
        if let Some((level, content)) = parse_heading(line) {
            let _ = writeln!(out, "<h{level}>{}</h{level}>", render_inline(content));
            i += 1;
            continue;
        }

        // Block-level HTML div (e.g., background color box from MARKOne)
        if trimmed.to_ascii_lowercase().starts_with("<div ") {
            if let Some((raw, _)) = try_safe_inline_html(trimmed) {
                if trimmed.to_ascii_lowercase().ends_with("</div>") {
                    out.push_str(trimmed);
                    out.push('\n');
                    i += 1;
                    continue;
                }
                let _ = raw;
            }
        }

        // Blockquote
        if trimmed.starts_with('>') {
            let mut quote_lines = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim_start();
                if let Some(rest) = t.strip_prefix('>') {
                    quote_lines.push(rest.trim_start());
                    i += 1;
                } else {
                    break;
                }
            }
            out.push_str("<blockquote>");
            out.push_str(&markdown_to_html(&quote_lines.join("\n")));
            out.push_str("</blockquote>\n");
            continue;
        }

        // GFM Pipe Table
        if i + 1 < lines.len() && line.contains('|') {
            if let Some(aligns) = parse_table_separator(lines[i + 1]) {
                let headers = split_table_row(line);
                if headers.len() == aligns.len() {
                    out.push_str("<table><thead><tr>");
                    for (col_idx, h) in headers.iter().enumerate() {
                        let attr = align_attr(aligns[col_idx]);
                        let _ = write!(out, "<th{attr}>{}</th>", render_inline(h));
                    }
                    out.push_str("</tr></thead><tbody>");
                    i += 2;
                    while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
                        let row = split_table_row(lines[i]);
                        out.push_str("<tr>");
                        for (col_idx, align) in aligns.iter().enumerate() {
                            let cell = row.get(col_idx).map(String::as_str).unwrap_or("");
                            let attr = align_attr(*align);
                            let _ = write!(out, "<td{attr}>{}</td>", render_inline(cell));
                        }
                        out.push_str("</tr>");
                        i += 1;
                    }
                    out.push_str("</tbody></table>\n");
                    continue;
                }
            }
        }

        // Unordered list (including task checklists)
        if parse_unordered_item(line).is_some() {
            out.push_str("<ul>\n");
            while i < lines.len() {
                if let Some(item_text) = parse_unordered_item(lines[i]) {
                    if let Some(rest) = item_text.strip_prefix("[ ] ") {
                        let _ = writeln!(
                            out,
                            "<li class=\"task-list-item\"><input type=\"checkbox\"> {}</li>",
                            render_inline(rest)
                        );
                    } else if let Some(rest) = item_text
                        .strip_prefix("[x] ")
                        .or_else(|| item_text.strip_prefix("[X] "))
                    {
                        let _ = writeln!(
                            out,
                            "<li class=\"task-list-item\"><input type=\"checkbox\" checked> {}</li>",
                            render_inline(rest)
                        );
                    } else {
                        let _ = writeln!(out, "<li>{}</li>", render_inline(item_text));
                    }
                    i += 1;
                } else {
                    break;
                }
            }
            out.push_str("</ul>\n");
            continue;
        }

        // Ordered list
        if parse_ordered_item(line).is_some() {
            out.push_str("<ol>\n");
            while i < lines.len() {
                if let Some(item_text) = parse_ordered_item(lines[i]) {
                    let _ = writeln!(out, "<li>{}</li>", render_inline(item_text));
                    i += 1;
                } else {
                    break;
                }
            }
            out.push_str("</ol>\n");
            continue;
        }

        // Paragraph (with soft line breaks -> <br> like marked.setOptions({ breaks: true }))
        let mut para_lines = Vec::new();
        while i < lines.len() {
            let cur = lines[i];
            if cur.trim().is_empty()
                || cur.trim().starts_with("```")
                || is_hr(cur)
                || parse_heading(cur).is_some()
                || cur.trim_start().starts_with('>')
                || parse_unordered_item(cur).is_some()
                || parse_ordered_item(cur).is_some()
            {
                break;
            }
            para_lines.push(render_inline(cur));
            i += 1;
        }
        if !para_lines.is_empty() {
            out.push_str("<p>");
            out.push_str(&para_lines.join("<br>"));
            out.push_str("</p>\n");
        }
    }

    out
}

pub fn export_standalone_html(title: &str, markdown: &str, dark: bool) -> String {
    let body = markdown_to_html(markdown);
    let (bg, fg, code_bg, border, link) = if dark {
        ("#0d0d0d", "#f0f0f0", "#333333", "#666666", "#00e1ff")
    } else {
        ("#ffffff", "#171717", "#e5e5e5", "#585858", "#0000ff")
    };
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"UTF-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n<title>{}</title>\n<style>\nbody {{ font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; background: {bg}; color: {fg}; max-width: 860px; margin: 2rem auto; padding: 0 1.5rem; line-height: 1.6; }}\nh1 {{ font-size: 2em; }} h2 {{ font-size: 1.5em; }} h3 {{ font-size: 1.17em; }}\nblockquote {{ border-left: 4px solid {border}; padding-left: 1em; margin: 1em 0; opacity: 0.85; }}\ncode {{ background: {code_bg}; padding: 0.2em 0.4em; border-radius: 3px; font-family: Consolas, monospace; }}\npre {{ background: {code_bg}; padding: 1em; border-radius: 5px; overflow-x: auto; }}\npre code {{ background: transparent; padding: 0; }}\na {{ color: {link}; }}\ntable {{ border-collapse: collapse; margin: 1em 0; width: 100%; }}\nth, td {{ border: 1px solid {border}; padding: 0.5em 0.75em; }}\nimg {{ max-width: 100%; height: auto; }}\n</style>\n</head>\n<body>\n{body}</body>\n</html>\n",
        escape_html(title)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_gfm_blocks_and_inline_styles() {
        let md = "\
# Title
## Subtitle

Paragraph with **bold**, *italic*, ~~strike~~, and `code`.

- [ ] todo
- [x] done

1. first
2. second

> quoted line

| Col A | Col B |
| :--- | ---: |
| left | 42 |

<span style=\"color:#ef4444\">red</span> <mark style=\"background:#fef08a\">hi</mark>
";
        let html = markdown_to_html(md);
        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<h2>Subtitle</h2>"));
        assert!(html.contains("<strong>bold</strong>"));
        assert!(html.contains("<em>italic</em>"));
        assert!(html.contains("<del>strike</del>"));
        assert!(html.contains("<code>code</code>"));
        assert!(html.contains("<input type=\"checkbox\"> todo"));
        assert!(html.contains("<input type=\"checkbox\" checked> done"));
        assert!(html.contains("<ol>"));
        assert!(html.contains("<blockquote>"));
        assert!(html.contains("<th style=\"text-align:left\">Col A</th>"));
        assert!(html.contains("<td style=\"text-align:right\">42</td>"));
        assert!(html.contains("<span style=\"color:#ef4444\">red</span>"));
        assert!(html.contains("<mark style=\"background:#fef08a\">hi</mark>"));
    }

    #[test]
    fn computes_stats_and_density() {
        let text = "Hello world. Hello again!\n\nSecond paragraph here.";
        let stats = compute_stats(text);
        assert_eq!(stats.paragraphs, 2);
        assert_eq!(stats.sentences, 3);
        assert_eq!(stats.words, 7);
        assert_eq!(stats.chars_with_spaces, text.chars().count());

        let density = compute_selection_density(text, "hello").unwrap();
        assert_eq!(density.occurrences, 2);
        assert!((density.percentage - (2.0 / 7.0 * 100.0)).abs() < 0.1);
    }

    #[test]
    fn exports_standalone_html() {
        let html = export_standalone_html("Doc.md", "# Hi\n\nBody", true);
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("<title>Doc.md</title>"));
        assert!(html.contains("<h1>Hi</h1>"));
    }
}
