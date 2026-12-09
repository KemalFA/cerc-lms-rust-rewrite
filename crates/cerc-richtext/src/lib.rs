pub mod ast;
pub mod html;
pub mod markdown;

use cerc_domain::{CourseStatus, Division};

/// Input payload passed to [`export_course_markdown`].
#[derive(Debug, Clone)]
pub struct CourseExportInput {
    pub title: String,
    pub slug: String,
    pub division: Division,
    pub status: CourseStatus,
    pub small_description: String,
    pub description: String,
    pub author_name: Option<String>,
    pub created_at_iso: String,
    pub updated_at_iso: String,
    pub chapters: Vec<ChapterExportInput>,
}

#[derive(Debug, Clone)]
pub struct ChapterExportInput {
    pub title: String,
    pub lessons: Vec<LessonExportInput>,
}

#[derive(Debug, Clone)]
pub struct LessonExportInput {
    pub title: String,
    pub description: Option<String>,
}

pub fn render_prosemirror_html(raw: Option<&str>) -> String {
    html::render_html(raw)
}

pub fn is_content_empty(raw: Option<&str>) -> bool {
    ast::is_doc_empty(raw)
}

pub fn prosemirror_to_markdown(raw: Option<&str>) -> String {
    markdown::to_markdown(raw)
}

pub fn export_course_markdown(course: &CourseExportInput, exported_by: &str) -> (String, String) {
    markdown::export_course(course, exported_by)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_heading_and_strips_xss() {
        let doc = r#"{
            "type": "doc",
            "content": [
                {
                    "type": "heading",
                    "attrs": { "level": 2 },
                    "content": [{ "type": "text", "text": "Hello", "marks": [{ "type": "bold" }] }]
                },
                {
                    "type": "paragraph",
                    "content": [{
                        "type": "text",
                        "text": "Click",
                        "marks": [{ "type": "link", "attrs": { "href": "javascript:alert(1)" } }]
                    }]
                }
            ]
        }"#;
        let out = render_prosemirror_html(Some(doc));
        assert!(out.contains("<h2><strong>Hello</strong></h2>"));
        assert!(!out.contains("javascript:"));
    }

    #[test]
    fn detects_empty_doc_and_exports_markdown() {
        let empty = r#"{"type":"doc","content":[{"type":"paragraph"}]}"#;
        assert!(is_content_empty(Some(empty)));
        assert!(is_content_empty(None));

        let course = CourseExportInput {
            title: "Rust 101".to_string(),
            slug: "rust-101".to_string(),
            division: Division::Software,
            status: CourseStatus::Published,
            small_description: "Learn Rust".to_string(),
            description: r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Intro"}]}]}"#.to_string(),
            author_name: Some("Admin".to_string()),
            created_at_iso: "2026-01-01T00:00:00Z".to_string(),
            updated_at_iso: "2026-01-02T00:00:00Z".to_string(),
            chapters: vec![ChapterExportInput {
                title: "Basics".to_string(),
                lessons: vec![LessonExportInput {
                    title: "Ownership".to_string(),
                    description: None,
                }],
            }],
        };

        let (md, filename) = export_course_markdown(&course, "Ada");
        assert!(filename.starts_with("rust-101-"));
        assert!(filename.ends_with(".md"));
        assert!(md.contains("# Rust 101"));
        assert!(md.contains("## Chapter: Basics"));
        assert!(md.contains("### Lesson: Ownership"));
        assert!(md.contains("by Ada"));
    }
}
