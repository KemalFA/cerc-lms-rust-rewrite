use std::fmt::Write as _;

use crate::ast::{parse_prosemirror_doc, PmMark, PmNode};
use crate::CourseExportInput;

pub fn to_markdown(raw: Option<&str>) -> String {
    let Some(doc) = parse_prosemirror_doc(raw) else {
        return String::new();
    };

    let mut out = String::new();
    for (idx, child) in doc.content.iter().enumerate() {
        if idx > 0 && !out.ends_with("\n\n") {
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push('\n');
        }
        render_block(child, &mut out, None);
    }
    out.trim().to_string()
}

pub fn export_course(course: &CourseExportInput, exported_by: &str) -> (String, String) {
    let exported_at = chrono_now_iso();
    let mut lines = Vec::new();

    lines.push("---".to_string());
    lines.push(format!("title: \"{}\"", course.title.replace('"', "\\\"")));
    lines.push(format!("slug: {}", course.slug));
    lines.push(format!("division: {}", course.division.as_str()));
    lines.push(format!("status: {}", course.status.as_str()));
    lines.push(format!("created: {}", course.created_at_iso));
    lines.push(format!("updated: {}", course.updated_at_iso));
    lines.push(format!("exported: {exported_at}"));
    lines.push(format!(
        "author: {}",
        course.author_name.as_deref().unwrap_or("Unknown")
    ));
    lines.push("---".to_string());
    lines.push(String::new());

    lines.push(format!("# {}", course.title));
    lines.push(String::new());

    if !course.small_description.trim().is_empty() {
        let quoted = course.small_description.replace('\n', "\n> ");
        lines.push(format!("> {quoted}"));
        lines.push(String::new());
    }

    if !course.description.trim().is_empty() {
        lines.push("## Description".to_string());
        lines.push(String::new());
        lines.push(to_markdown(Some(&course.description)));
        lines.push(String::new());
    }

    lines.push("---".to_string());
    lines.push(String::new());
    lines.push("# Course Content".to_string());
    lines.push(String::new());

    if course.chapters.is_empty() {
        lines.push("*No chapters in this course*".to_string());
        lines.push(String::new());
    } else {
        for chapter in &course.chapters {
            lines.push(format!("## Chapter: {}", chapter.title));
            lines.push(String::new());

            if chapter.lessons.is_empty() {
                lines.push("*No lessons in this chapter*".to_string());
                lines.push(String::new());
            } else {
                for lesson in &chapter.lessons {
                    lines.push(format!("### Lesson: {}", lesson.title));
                    lines.push(String::new());
                    let lesson_md = to_markdown(lesson.description.as_deref());
                    if !lesson_md.trim().is_empty() {
                        lines.push(lesson_md);
                        lines.push(String::new());
                    }
                }
            }
        }
    }

    lines.push("---".to_string());
    lines.push(String::new());
    lines.push(format!(
        "*Exported from CERC LMS on {exported_at} by {exported_by}*"
    ));

    let safe_title = if !course.slug.trim().is_empty() {
        course.slug.clone()
    } else {
        cerc_domain::slugify(&course.title)
    };
    let date_prefix = exported_at.split('T').next().unwrap_or("export");
    let filename = format!("{safe_title}-{date_prefix}.md");

    (lines.join("\n"), filename)
}

fn chrono_now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn render_block(node: &PmNode, out: &mut String, list_prefix: Option<&str>) {
    match node.node_type.as_str() {
        "paragraph" => {
            if let Some(prefix) = list_prefix {
                out.push_str(prefix);
            }
            render_inline_children(&node.content, out);
        }
        "heading" => {
            let level = node.attr_u64("level").unwrap_or(1).clamp(1, 6) as usize;
            for _ in 0..level {
                out.push('#');
            }
            out.push(' ');
            render_inline_children(&node.content, out);
        }
        "bulletList" => {
            for (idx, item) in node.content.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                render_list_item(item, "- ", out);
            }
        }
        "orderedList" => {
            let start = node.attr_u64("start").unwrap_or(1);
            for (idx, item) in node.content.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                let prefix = format!("{}. ", start + idx as u64);
                render_list_item(item, &prefix, out);
            }
        }
        "blockquote" => {
            let mut inner = String::new();
            for (idx, child) in node.content.iter().enumerate() {
                if idx > 0 {
                    inner.push('\n');
                }
                render_block(child, &mut inner, None);
            }
            for (idx, line) in inner.lines().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                let _ = write!(out, "> {line}");
            }
        }
        "codeBlock" => {
            let lang = node.attr_str("language").unwrap_or("");
            let _ = writeln!(out, "```{lang}");
            for child in &node.content {
                if let Some(t) = &child.text {
                    out.push_str(t);
                }
            }
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str("```");
        }
        "horizontalRule" => out.push_str("---"),
        "image" => {
            if let Some(src) = node.attr_str("src") {
                let alt = node.attr_str("alt").unwrap_or("image");
                let _ = write!(out, "![{alt}]({src})");
            }
        }
        "youtube" => {
            if let Some(src) = node.attr_str("src") {
                let _ = write!(out, "[YouTube Video]({src})");
            }
        }
        "table" => render_table(node, out),
        _ => {
            for child in &node.content {
                render_block(child, out, None);
            }
        }
    }
}

fn render_list_item(item: &PmNode, prefix: &str, out: &mut String) {
    for (idx, child) in item.content.iter().enumerate() {
        if idx == 0 {
            render_block(child, out, Some(prefix));
        } else {
            out.push('\n');
            render_block(child, out, Some("  "));
        }
    }
}

fn render_table(table: &PmNode, out: &mut String) {
    for (row_idx, row) in table.content.iter().enumerate() {
        if row.node_type != "tableRow" {
            continue;
        }
        let mut cells = Vec::new();
        for cell in &row.content {
            let mut cell_text = String::new();
            for child in &cell.content {
                render_block(child, &mut cell_text, None);
            }
            cells.push(cell_text.replace('|', "\\|").replace('\n', " "));
        }
        let _ = writeln!(out, "| {} |", cells.join(" | "));
        if row_idx == 0 {
            let sep = vec!["---"; cells.len().max(1)];
            let _ = writeln!(out, "| {} |", sep.join(" | "));
        }
    }
}

fn render_inline_children(children: &[PmNode], out: &mut String) {
    for child in children {
        match child.node_type.as_str() {
            "text" => {
                let text = child.text.as_deref().unwrap_or("");
                out.push_str(&apply_md_marks(text, &child.marks));
            }
            "hardBreak" => out.push_str("  \n"),
            "image" => {
                if let Some(src) = child.attr_str("src") {
                    let alt = child.attr_str("alt").unwrap_or("image");
                    let _ = write!(out, "![{alt}]({src})");
                }
            }
            _ => render_inline_children(&child.content, out),
        }
    }
}

fn apply_md_marks(text: &str, marks: &[PmMark]) -> String {
    let mut acc = text.to_string();
    for mark in marks {
        match mark.mark_type.as_str() {
            "bold" => acc = format!("**{acc}**"),
            "italic" => acc = format!("*{acc}*"),
            "strike" => acc = format!("~~{acc}~~"),
            "code" => acc = format!("`{acc}`"),
            "link" => {
                if let Some(href) = mark.attr_str("href") {
                    acc = format!("[{acc}]({href})");
                }
            }
            _ => {}
        }
    }
    acc
}
