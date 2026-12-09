use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use ammonia::Builder;

use crate::ast::{parse_prosemirror_doc, PmMark, PmNode};

pub fn render_html(raw: Option<&str>) -> String {
    let Some(doc) = parse_prosemirror_doc(raw) else {
        return String::new();
    };

    let mut raw_html = String::new();
    for child in &doc.content {
        render_node(child, &mut raw_html);
    }

    sanitize_html(&raw_html)
}

fn render_node(node: &PmNode, out: &mut String) {
    match node.node_type.as_str() {
        "paragraph" => {
            let style = build_block_style(node);
            if style.is_empty() {
                out.push_str("<p>");
            } else {
                let _ = write!(out, r#"<p style="{style}">"#);
            }
            render_children(&node.content, out);
            out.push_str("</p>");
        }
        "heading" => {
            let level = node.attr_u64("level").unwrap_or(1).clamp(1, 6);
            let style = build_block_style(node);
            if style.is_empty() {
                let _ = write!(out, "<h{level}>");
            } else {
                let _ = write!(out, r#"<h{level} style="{style}">"#);
            }
            render_children(&node.content, out);
            let _ = write!(out, "</h{level}>");
        }
        "text" => {
            let text = node.text.as_deref().unwrap_or("");
            let escaped = html_escape::encode_text(text);
            out.push_str(&apply_marks(&escaped, &node.marks));
        }
        "bulletList" => {
            out.push_str("<ul>");
            render_children(&node.content, out);
            out.push_str("</ul>");
        }
        "orderedList" => {
            if let Some(start) = node.attr_u64("start").filter(|&s| s != 1) {
                let _ = write!(out, r#"<ol start="{start}">"#);
            } else {
                out.push_str("<ol>");
            }
            render_children(&node.content, out);
            out.push_str("</ol>");
        }
        "listItem" => {
            out.push_str("<li>");
            render_children(&node.content, out);
            out.push_str("</li>");
        }
        "blockquote" => {
            out.push_str("<blockquote>");
            render_children(&node.content, out);
            out.push_str("</blockquote>");
        }
        "codeBlock" => {
            let lang = node
                .attr_str("language")
                .filter(|l| l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
            match lang {
                Some(l) if !l.is_empty() => {
                    let _ = write!(out, r#"<pre><code class="language-{l}">"#);
                }
                _ => out.push_str("<pre><code>"),
            }
            for child in &node.content {
                if let Some(t) = &child.text {
                    out.push_str(&html_escape::encode_text(t));
                }
            }
            out.push_str("</code></pre>");
        }
        "horizontalRule" => out.push_str("<hr />"),
        "hardBreak" => out.push_str("<br />"),
        "table" => {
            out.push_str(r#"<div class="overflow-x-auto my-4"><table>"#);
            render_children(&node.content, out);
            out.push_str("</table></div>");
        }
        "tableRow" => {
            out.push_str("<tr>");
            render_children(&node.content, out);
            out.push_str("</tr>");
        }
        "tableHeader" => {
            render_table_cell("th", node, out);
        }
        "tableCell" => {
            render_table_cell("td", node, out);
        }
        "image" => {
            if let Some(src) = node.attr_str("src").filter(|s| is_safe_url(s)) {
                let escaped_src = html_escape::encode_double_quoted_attribute(src);
                let alt = html_escape::encode_double_quoted_attribute(
                    node.attr_str("alt").unwrap_or(""),
                );
                let mut width_attr = String::new();
                if let Some(w) = node.attr_u64("width") {
                    let _ = write!(width_attr, r#" width="{w}""#);
                }
                let _ = write!(
                    out,
                    r#"<img src="{escaped_src}" alt="{alt}" class="rounded-lg border shadow-sm max-w-full h-auto my-4"{width_attr} />"#
                );
            }
        }
        "youtube" => {
            if let Some(src) = node.attr_str("src").and_then(extract_youtube_embed_url) {
                let escaped_src = html_escape::encode_double_quoted_attribute(&src);
                let _ = write!(
                    out,
                    r#"<div class="w-full aspect-video rounded-lg shadow-sm border my-4 overflow-hidden"><iframe src="{escaped_src}" class="w-full h-full" title="YouTube video player" frameborder="0" allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture" allowfullscreen></iframe></div>"#
                );
            }
        }
        _ => {
            render_children(&node.content, out);
        }
    }
}

fn render_children(children: &[PmNode], out: &mut String) {
    for child in children {
        render_node(child, out);
    }
}

fn render_table_cell(tag: &str, node: &PmNode, out: &mut String) {
    let mut attrs = String::new();
    if let Some(colspan) = node.attr_u64("colspan").filter(|&c| c > 1) {
        let _ = write!(attrs, r#" colspan="{colspan}""#);
    }
    if let Some(rowspan) = node.attr_u64("rowspan").filter(|&r| r > 1) {
        let _ = write!(attrs, r#" rowspan="{rowspan}""#);
    }
    let _ = write!(out, "<{tag}{attrs}>");
    render_children(&node.content, out);
    let _ = write!(out, "</{tag}>");
}

fn apply_marks(initial: &str, marks: &[PmMark]) -> String {
    let mut acc = initial.to_string();
    for mark in marks {
        match mark.mark_type.as_str() {
            "bold" => acc = format!("<strong>{acc}</strong>"),
            "italic" => acc = format!("<em>{acc}</em>"),
            "strike" => acc = format!("<s>{acc}</s>"),
            "underline" => acc = format!("<u>{acc}</u>"),
            "code" => acc = format!("<code>{acc}</code>"),
            "link" => {
                if let Some(href) = mark.attr_str("href").filter(|u| is_safe_url(u)) {
                    let escaped = html_escape::encode_double_quoted_attribute(href);
                    acc = format!(
                        r#"<a href="{escaped}" target="_blank" rel="noopener noreferrer">{acc}</a>"#
                    );
                }
            }
            "textStyle" => {
                let mut styles = Vec::new();
                if let Some(ff) = mark.attr_str("fontFamily").and_then(sanitize_css_value) {
                    styles.push(format!("font-family: {ff}"));
                }
                if let Some(fs) = mark.attr_str("fontSize").and_then(sanitize_css_value) {
                    styles.push(format!("font-size: {fs}"));
                }
                if let Some(lh) = mark.attr_str("lineHeight").and_then(sanitize_css_value) {
                    styles.push(format!("line-height: {lh}"));
                }
                if let Some(color) = mark.attr_str("color").and_then(sanitize_css_value) {
                    styles.push(format!("color: {color}"));
                }
                if !styles.is_empty() {
                    let joined = styles.join("; ");
                    let style_str = html_escape::encode_double_quoted_attribute(&joined);
                    acc = format!(r#"<span style="{style_str}">{acc}</span>"#);
                }
            }
            _ => {}
        }
    }
    acc
}

fn build_block_style(node: &PmNode) -> String {
    let Some(align) = node.attr_str("textAlign") else {
        return String::new();
    };
    match align {
        "left" | "center" | "right" | "justify" => format!("text-align: {align}"),
        _ => String::new(),
    }
}

fn sanitize_css_value(val: &str) -> Option<String> {
    let trimmed = val.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("url(") || lower.contains("expression(") || lower.contains(';') {
        return None;
    }
    if trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | ',' | '.' | '#' | '%' | '\'' | '"'))
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn is_safe_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with('/')
}

pub fn extract_youtube_embed_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return None;
    }

    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;

    let (host, path_and_query) = without_scheme.split_once('/')?;
    let host_lower = host.to_ascii_lowercase();

    let video_id = match host_lower.as_str() {
        "youtu.be" => path_and_query.split(['?', '&', '/']).next(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtube-nocookie.com"
        | "www.youtube-nocookie.com" => {
            if let Some(rest) = path_and_query.strip_prefix("embed/") {
                rest.split(['?', '&', '/']).next()
            } else if let Some(rest) = path_and_query.strip_prefix("shorts/") {
                rest.split(['?', '&', '/']).next()
            } else if let Some(query) = path_and_query.split_once('?').map(|(_, q)| q) {
                query
                    .split('&')
                    .find_map(|pair| pair.strip_prefix("v="))
            } else {
                None
            }
        }
        _ => None,
    }?;

    if !video_id.is_empty()
        && video_id.len() <= 32
        && video_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Some(format!("https://www.youtube-nocookie.com/embed/{video_id}"))
    } else {
        None
    }
}

fn sanitize_html(html: &str) -> String {
    let mut tags: HashSet<&str> = ammonia::Builder::default().clone_tags();
    tags.insert("iframe");
    tags.insert("u");
    tags.insert("s");

    let mut tag_attrs: HashMap<&str, HashSet<&str>> = HashMap::new();
    tag_attrs.insert("p", HashSet::from(["style"]));
    tag_attrs.insert("h1", HashSet::from(["style"]));
    tag_attrs.insert("h2", HashSet::from(["style"]));
    tag_attrs.insert("h3", HashSet::from(["style"]));
    tag_attrs.insert("h4", HashSet::from(["style"]));
    tag_attrs.insert("h5", HashSet::from(["style"]));
    tag_attrs.insert("h6", HashSet::from(["style"]));
    tag_attrs.insert("span", HashSet::from(["style"]));
    tag_attrs.insert("ol", HashSet::from(["start"]));
    tag_attrs.insert("code", HashSet::from(["class"]));
    tag_attrs.insert("div", HashSet::from(["class"]));
    tag_attrs.insert("td", HashSet::from(["colspan", "rowspan"]));
    tag_attrs.insert("th", HashSet::from(["colspan", "rowspan"]));
    tag_attrs.insert("img", HashSet::from(["src", "alt", "class", "width"]));
    tag_attrs.insert(
        "iframe",
        HashSet::from([
            "src",
            "class",
            "title",
            "frameborder",
            "allow",
            "allowfullscreen",
        ]),
    );

    let mut builder = Builder::default();
    builder
        .tags(tags)
        .tag_attributes(tag_attrs)
        .add_allowed_classes("code", &["language-rust", "language-ts", "language-js", "language-python", "language-bash", "language-sql", "language-json", "language-html", "language-css"])
        .url_relative(ammonia::UrlRelative::PassThrough)
        .attribute_filter(|element, attribute, value| {
            if element == "iframe" && attribute == "src" {
                if value.starts_with("https://www.youtube-nocookie.com/embed/") {
                    Some(Cow::Borrowed(value))
                } else {
                    None
                }
            } else {
                Some(Cow::Borrowed(value))
            }
        });

    builder.clean(html).to_string()
}
