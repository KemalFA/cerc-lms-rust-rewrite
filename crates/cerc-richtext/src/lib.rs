use cerc_domain::{CourseStatus, Division};

/// Input payload passed to [`export_course_markdown`] (Slice 1B implements full AST serialization).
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

/// Wave 0 stub — Slice 1B replaces this with full ProseMirror JSON -> ammonia-sanitized HTML.
pub fn render_prosemirror_html(raw: Option<&str>) -> String {
    match raw {
        Some(text) if !text.trim().is_empty() => {
            let html = format!("<p>{}</p>", html_escape::encode_text(text));
            ammonia::clean(&html)
        }
        _ => String::new(),
    }
}

/// Wave 0 stub — Slice 1B implements recursive empty-doc inspection.
pub fn is_content_empty(raw: Option<&str>) -> bool {
    raw.map(|s| s.trim().is_empty()).unwrap_or(true)
}

/// Wave 0 stub — Slice 1B implements full ProseMirror JSON -> Markdown serialization.
pub fn prosemirror_to_markdown(raw: Option<&str>) -> String {
    raw.unwrap_or_default().to_string()
}

/// Wave 0 stub — Slice 1B implements course frontmatter + chapter/lesson Markdown generation.
pub fn export_course_markdown(course: &CourseExportInput, exported_by: &str) -> (String, String) {
    let md = format!("# {}\n\n*Exported by {}*\n", course.title, exported_by);
    let filename = format!("{}.md", course.slug);
    (md, filename)
}
