use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct PmNode {
    #[serde(rename = "type")]
    pub node_type: String,
    #[serde(default)]
    pub attrs: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub content: Vec<PmNode>,
    #[serde(default)]
    pub marks: Vec<PmMark>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PmMark {
    #[serde(rename = "type")]
    pub mark_type: String,
    #[serde(default)]
    pub attrs: HashMap<String, serde_json::Value>,
}

impl PmNode {
    pub fn attr_str(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).and_then(|v| v.as_str())
    }

    pub fn attr_u64(&self, key: &str) -> Option<u64> {
        self.attrs.get(key).and_then(|v| v.as_u64())
    }
}

impl PmMark {
    pub fn attr_str(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).and_then(|v| v.as_str())
    }
}

/// Parse stored TipTap JSON or wrap plain text in a single paragraph doc.
pub fn parse_prosemirror_doc(raw: Option<&str>) -> Option<PmNode> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }

    match serde_json::from_str::<PmNode>(raw) {
        Ok(node) if node.node_type == "doc" => Some(node),
        Ok(_) => None,
        Err(_) => Some(PmNode {
            node_type: "doc".to_string(),
            attrs: HashMap::new(),
            content: vec![PmNode {
                node_type: "paragraph".to_string(),
                attrs: HashMap::new(),
                content: vec![PmNode {
                    node_type: "text".to_string(),
                    attrs: HashMap::new(),
                    content: Vec::new(),
                    marks: Vec::new(),
                    text: Some(raw.to_string()),
                }],
                marks: Vec::new(),
                text: None,
            }],
            marks: Vec::new(),
            text: None,
        }),
    }
}

pub fn is_doc_empty(raw: Option<&str>) -> bool {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };

    let Ok(doc) = serde_json::from_str::<PmNode>(raw) else {
        return false;
    };

    if doc.node_type != "doc" || doc.content.is_empty() {
        return true;
    }

    doc.content.iter().all(|node| {
        node.node_type == "paragraph"
            && (node.content.is_empty()
                || node.content.iter().all(|child| {
                    child.node_type == "text"
                        && child.text.as_deref().unwrap_or("").trim().is_empty()
                }))
    })
}
