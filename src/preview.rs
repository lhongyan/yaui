use crate::model::{Arena, PreviewSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    SectionTitle,
    Field,
    CodeFence,
    CodeLine,
    Heading,
    ListItem,
    Blank,
    Text,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewLine {
    pub display: String,
    pub raw_value: Option<String>,
    pub kind: LineKind,
}

fn plain_line(display: String, kind: LineKind) -> PreviewLine {
    PreviewLine { display, raw_value: None, kind }
}

fn is_list_item(s: &str) -> bool {
    let t = s.trim_start();
    if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
        return true;
    }
    let digits: usize = t.chars().take_while(|c| c.is_ascii_digit()).count();
    digits > 0 && t.chars().skip(digits).take(2).collect::<String>() == ". "
}

pub fn classify_text_lines(text: &str) -> Vec<PreviewLine> {
    let mut out = Vec::new();
    let mut fence: Option<String> = None;
    for raw in text.split('\n') {
        let trimmed = raw.trim_start();
        let marker = if trimmed.starts_with("```") {
            Some("```")
        } else if trimmed.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        };
        if let Some(m) = marker {
            match &fence {
                Some(cur) if cur == m => {
                    out.push(plain_line(raw.to_string(), LineKind::CodeFence));
                    fence = None;
                    continue;
                }
                None => {
                    fence = Some(m.to_string());
                    out.push(plain_line(raw.to_string(), LineKind::CodeFence));
                    continue;
                }
                Some(_) => {}
            }
        }
        let kind = if fence.is_some() {
            LineKind::CodeLine
        } else if raw.trim().is_empty() {
            LineKind::Blank
        } else if trimmed.starts_with('#') {
            LineKind::Heading
        } else if is_list_item(raw) {
            LineKind::ListItem
        } else {
            LineKind::Text
        };
        out.push(plain_line(raw.to_string(), kind));
    }
    out
}

pub fn default_json_preview(raw: &serde_json::Value) -> Vec<PreviewLine> {
    let s = serde_json::to_string_pretty(raw).unwrap_or_else(|_| "{}".to_string());
    classify_text_lines(&s)
}

pub fn build_own_preview(arena: &Arena, idx: usize, show_secrets: bool) -> Option<Vec<PreviewLine>> {
    let node = &arena.nodes[idx];
    if node.is_dir {
        let total = node.children.len();
        let dirs = node
            .children
            .iter()
            .filter(|&&c| arena.nodes[c].is_dir)
            .count();
        let mut out = Vec::new();
        out.push(plain_line(format!("共 {} 项（{} 个目录）", total, dirs), LineKind::Text));
        out.push(plain_line(String::new(), LineKind::Blank));
        for &c in &node.children {
            let cn = &arena.nodes[c];
            let text = if cn.is_dir { format!("/{}", cn.name) } else { cn.name.clone() };
            out.push(plain_line(text, LineKind::Text));
        }
        return Some(out);
    }
    match node.preview.as_ref() {
        Some(PreviewSpec::Sections(sections)) if !sections.is_empty() => {
            let mut out = Vec::new();
            out.push(plain_line(node.name.clone(), LineKind::Text));
            out.push(plain_line(String::new(), LineKind::Blank));
            for (si, sec) in sections.iter().enumerate() {
                if si > 0 {
                    out.push(plain_line(String::new(), LineKind::Blank));
                }
                out.push(plain_line(format!("── {} ──", sec.title), LineKind::SectionTitle));
                for f in &sec.fields {
                    if f.secret && !show_secrets {
                        out.push(PreviewLine {
                            display: format!("{}：••••••••", f.label),
                            raw_value: Some(f.value.clone()),
                            kind: LineKind::Field,
                        });
                    } else {
                        let mut parts = f.value.split('\n');
                        let first = parts.next().unwrap_or("");
                        out.push(PreviewLine {
                            display: format!("{}：{}", f.label, first),
                            raw_value: Some(f.value.clone()),
                            kind: LineKind::Field,
                        });
                        for extra in parts {
                            out.push(plain_line(extra.to_string(), LineKind::Text));
                        }
                    }
                }
            }
            while out.last().map(|l| l.kind == LineKind::Blank).unwrap_or(false) {
                out.pop();
            }
            Some(out)
        }
        Some(PreviewSpec::Text(t)) if !t.is_empty() => Some(classify_text_lines(t)),
        _ => None,
    }
}

pub fn preview_cmd_input_json(arena: &Arena, idx: usize) -> String {
    let node = &arena.nodes[idx];
    let mut val = node.raw.clone();
    if !val.is_object() {
        val = serde_json::json!({});
    }
    val["name"] = serde_json::json!(node.name);
    val["path"] = serde_json::json!(node.path);
    serde_json::to_string(&val).unwrap_or_else(|_| "{}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sections_card_masks_secret_and_keeps_raw_value() {
        let a = Arena::from_json(&json!([{
            "name": "邮箱 10908",
            "preview": {
                "sections": [
                    { "title": "登录凭据", "fields": [
                        { "label": "用户名", "value": "10908" },
                        { "label": "密码", "value": "topsecret", "secret": true }
                    ] },
                    { "title": "自定义字段", "fields": [
                        { "label": "submit", "value": "登录" }
                    ] }
                ]
            }
        }]))
        .unwrap();
        let idx = a.roots[0];
        let masked = build_own_preview(&a, idx, false).unwrap();
        assert_eq!(masked[0].display, "邮箱 10908");
        assert!(masked.iter().any(|l| l.kind == LineKind::SectionTitle && l.display.contains("登录凭据")));
        let pw_line = masked.iter().find(|l| l.kind == LineKind::Field && l.display.starts_with("密码：")).unwrap();
        assert_eq!(pw_line.display, "密码：••••••••");
        assert_eq!(pw_line.raw_value.as_deref(), Some("topsecret"));
        assert!(masked.iter().all(|l| !l.display.contains("topsecret")));
        assert_eq!(masked.last().unwrap().kind, LineKind::Field);

        let plain = build_own_preview(&a, idx, true).unwrap();
        assert!(plain.iter().any(|l| l.display == "密码：topsecret"));
    }

    #[test]
    fn dir_preview_and_priority_fallback() {
        let a = Arena::from_json(&json!([
            { "name": "dir", "children": [{ "name": "sub", "children": [] }, { "name": "f" }] },
            { "name": "no-preview" }
        ]))
        .unwrap();
        let lines = build_own_preview(&a, a.roots[0], false).unwrap();
        assert_eq!(lines[0].display, "共 2 项（1 个目录）");
        assert!(lines.iter().any(|l| l.display == "/sub"));
        assert!(lines.iter().any(|l| l.display == "f"));
        assert!(build_own_preview(&a, a.roots[1], false).is_none());
    }

    #[test]
    fn text_classification_handles_code_fences_headings_lists() {
        let t = "# Title\n- one\n1. two\n```lua\n# not heading\nlocal x = 1\n```\nplain\n\nend";
        let ls = classify_text_lines(t);
        let kinds: Vec<LineKind> = ls.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            vec![
                LineKind::Heading, LineKind::ListItem, LineKind::ListItem,
                LineKind::CodeFence, LineKind::CodeLine, LineKind::CodeLine,
                LineKind::CodeFence, LineKind::Text, LineKind::Blank, LineKind::Text
            ]
        );
        assert!(ls.iter().all(|l| l.raw_value.is_none()));
    }

    #[test]
    fn preview_cmd_json_contains_path_and_name() {
        let a = Arena::from_json(&json!([{
            "id": "1", "name": "n", "children": [{ "name": "c" }]
        }]))
        .unwrap();
        let child = a.nodes[a.roots[0]].children[0];
        let s = preview_cmd_input_json(&a, child);
        assert!(!s.contains('\n'));
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["path"], json!("n/c"));
        assert_eq!(v["name"], json!("c"));
    }
}
