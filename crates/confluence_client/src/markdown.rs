//! HTML/XHTML → Markdown conversion for Confluence Server 7.19.
//!
//! Confluence returns two body formats:
//! - `body.view`   → rendered HTML (default for chat zone)
//! - `body.storage` → XHTML with `ac:*` / `ri:*` macros
//!
//! Both are accepted. Storage-format macros are normalized to plain HTML
//! before delegating to `htmd::convert` (Apache-2.0). Conversion errors
//! degrade gracefully to a stripped-tag fallback rather than panicking.

use std::sync::OnceLock;

use htmd::HtmlToMarkdown;

/// Convert Confluence HTML or storage-format XHTML into Markdown.
///
/// Empty input returns an empty string. Conversion failures fall back to
/// a tag-stripped plain-text representation so the chat zone never panics.
pub fn confluence_view_to_markdown(html: &str) -> String {
    if html.trim().is_empty() {
        return String::new();
    }

    let normalized = normalize_confluence_xhtml(html);
    converter()
        .convert(&normalized)
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| strip_tags(&normalized).trim().to_string())
}

fn converter() -> &'static HtmlToMarkdown {
    static C: OnceLock<HtmlToMarkdown> = OnceLock::new();
    C.get_or_init(HtmlToMarkdown::new)
}

/// Lower Confluence storage-format quirks into HTML that `htmd` can render
/// faithfully. Conservative: only the most common macros are rewritten,
/// unknown `ac:*`/`ri:*` tags are left alone and ignored downstream.
fn normalize_confluence_xhtml(input: &str) -> String {
    let mut s = input.to_string();

    // <ac:rich-text-body>...</ac:rich-text-body>  →  unwrap
    s = s.replace("<ac:rich-text-body>", "");
    s = s.replace("</ac:rich-text-body>", "");

    // <ac:plain-text-body><![CDATA[...]]></ac:plain-text-body>  →  <pre><code>...</code></pre>
    s = rewrite_plain_text_body(&s);

    // <ac:structured-macro ac:name="code">...</ac:structured-macro> wrapper:
    // After the plain-text-body rewrite the <pre><code> is already inline.
    // Just strip the wrapper tags so they do not leak into output.
    s = strip_wrapper_tag(&s, "ac:structured-macro");

    // <ac:link><ri:url ri:value="HREF"/>LABEL</ac:link>  →  <a href="HREF">LABEL</a>
    s = rewrite_ri_url_links(&s);

    // <ac:link><ri:page ri:content-title="TITLE"/></ac:link>  →  <a>TITLE</a>
    s = rewrite_ri_page_links(&s);

    s
}

fn rewrite_plain_text_body(s: &str) -> String {
    let open = "<ac:plain-text-body><![CDATA[";
    let close = "]]></ac:plain-text-body>";
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find(open) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + open.len()..];
        if let Some(end) = after_open.find(close) {
            out.push_str("<pre><code>");
            out.push_str(&after_open[..end]);
            out.push_str("</code></pre>");
            rest = &after_open[end + close.len()..];
        } else {
            out.push_str(open);
            out.push_str(after_open);
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn strip_wrapper_tag(s: &str, tag: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let close = format!("</{tag}>");
    let open_prefix = format!("<{tag}");
    loop {
        if let Some(i) = rest.find(&open_prefix) {
            out.push_str(&rest[..i]);
            let after = &rest[i + open_prefix.len()..];
            if let Some(j) = after.find('>') {
                rest = &after[j + 1..];
                continue;
            } else {
                out.push_str(&open_prefix);
                out.push_str(after);
                return out;
            }
        }
        break;
    }
    out.push_str(rest);
    out.replace(&close, "")
}

fn rewrite_ri_url_links(s: &str) -> String {
    // <ac:link><ri:url ri:value="HREF"/>LABEL</ac:link>
    let open = "<ac:link>";
    let close = "</ac:link>";
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find(open) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + open.len()..];
        let Some(end) = after_open.find(close) else {
            out.push_str(open);
            out.push_str(after_open);
            return out;
        };
        let inner = &after_open[..end];
        let tail = &after_open[end + close.len()..];
        if let Some(href) = extract_ri_url(inner) {
            let label = strip_inline_ri(inner);
            let label = if label.trim().is_empty() {
                href.clone()
            } else {
                label
            };
            out.push_str(&format!("<a href=\"{href}\">{label}</a>"));
        } else {
            // Not a ri:url link — leave intact for the next pass.
            out.push_str(open);
            out.push_str(inner);
            out.push_str(close);
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

fn rewrite_ri_page_links(s: &str) -> String {
    let open = "<ac:link>";
    let close = "</ac:link>";
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find(open) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + open.len()..];
        let Some(end) = after_open.find(close) else {
            out.push_str(open);
            out.push_str(after_open);
            return out;
        };
        let inner = &after_open[..end];
        let tail = &after_open[end + close.len()..];
        if let Some(title) = extract_ri_page_title(inner) {
            out.push_str(&format!("<a>{title}</a>"));
        } else {
            // Unknown ac:link form — drop wrapper, keep inner text.
            out.push_str(&strip_inline_ri(inner));
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

fn extract_ri_url(inner: &str) -> Option<String> {
    let needle = "<ri:url ri:value=\"";
    let i = inner.find(needle)?;
    let after = &inner[i + needle.len()..];
    let j = after.find('"')?;
    Some(after[..j].to_string())
}

fn extract_ri_page_title(inner: &str) -> Option<String> {
    let needle = "<ri:page ri:content-title=\"";
    let i = inner.find(needle)?;
    let after = &inner[i + needle.len()..];
    let j = after.find('"')?;
    Some(after[..j].to_string())
}

fn strip_inline_ri(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        if let Some(j) = rest[i..].find('>') {
            rest = &rest[i + j + 1..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for ch in s.chars() {
        match ch {
            '<' => depth = depth.saturating_add(1),
            '>' if depth > 0 => depth -= 1,
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_yields_empty_markdown() {
        assert!(confluence_view_to_markdown("").is_empty());
        assert!(confluence_view_to_markdown("   \n\t  ").is_empty());
    }

    #[test]
    fn normalizes_ac_link_with_ri_url() {
        let xhtml =
            r#"<p>See <ac:link><ri:url ri:value="https://example.com"/>example</ac:link>.</p>"#;
        let md = confluence_view_to_markdown(xhtml);
        assert!(md.contains("example"), "label preserved: {md}");
        assert!(md.contains("https://example.com"), "href preserved: {md}");
    }

    #[test]
    fn normalizes_ac_link_with_ri_page() {
        let xhtml = r#"<p>See <ac:link><ri:page ri:content-title="Architecture"/></ac:link>.</p>"#;
        let md = confluence_view_to_markdown(xhtml);
        assert!(md.contains("Architecture"), "page title preserved: {md}");
    }

    #[test]
    fn normalizes_code_macro_to_fenced_block() {
        let xhtml = r#"<ac:structured-macro ac:name="code"><ac:plain-text-body><![CDATA[cargo build]]></ac:plain-text-body></ac:structured-macro>"#;
        let md = confluence_view_to_markdown(xhtml);
        assert!(md.contains("cargo build"), "code body preserved: {md}");
    }

    #[test]
    fn unwraps_rich_text_body() {
        let xhtml = "<ac:rich-text-body><p>Inner <strong>content</strong>.</p></ac:rich-text-body>";
        let md = confluence_view_to_markdown(xhtml);
        assert!(md.contains("Inner"), "inner text preserved: {md}");
        assert!(md.contains("content"), "bolded word preserved: {md}");
    }
}
