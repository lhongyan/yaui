use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub label: String,
    pub value: String,
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub title: String,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PreviewSpec {
    Sections(Vec<Section>),
    Text(String),
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: Option<String>,
    pub name: String,
    lower_name: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub is_dir: bool,
    pub path: String,
    pub preview: Option<PreviewSpec>,
    pub raw: Value,
}

#[derive(Debug, Default)]
pub struct Arena {
    pub nodes: Vec<Node>,
    pub roots: Vec<usize>,
}

fn value_as_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn parse_preview(v: Option<&Value>) -> Option<PreviewSpec> {
    let obj = v?.as_object()?;
    if let Some(arr) = obj.get("sections").and_then(|s| s.as_array()) {
        if !arr.is_empty() {
            let mut sections = Vec::new();
            for s in arr {
                let title = s.get("title").map(value_as_string).unwrap_or_default();
                let mut fields = Vec::new();
                if let Some(fs) = s.get("fields").and_then(|f| f.as_array()) {
                    for f in fs {
                        fields.push(Field {
                            label: f.get("label").map(value_as_string).unwrap_or_default(),
                            value: f.get("value").map(value_as_string).unwrap_or_default(),
                            secret: f.get("secret").and_then(|b| b.as_bool()).unwrap_or(false),
                        });
                    }
                }
                sections.push(Section { title, fields });
            }
            return Some(PreviewSpec::Sections(sections));
        }
    }
    if let Some(text) = obj.get("text").and_then(|t| t.as_str()) {
        if !text.is_empty() {
            return Some(PreviewSpec::Text(text.to_string()));
        }
    }
    None
}

fn add_json_node(
    val: &Value,
    parent: Option<usize>,
    parent_path: &str,
    out: &mut Vec<Node>,
) -> Result<usize, String> {
    let obj = val.as_object().ok_or("节点必须是 JSON 对象")?;
    let name = obj
        .get("name")
        .and_then(|n| n.as_str())
        .filter(|s| !s.is_empty())
        .ok_or("节点缺少非空字符串 name")?
        .to_string();
    let id = obj.get("id").and_then(|i| i.as_str()).map(|s| s.to_string());
    let path = if parent_path.is_empty() {
        name.clone()
    } else {
        format!("{}/{}", parent_path, name)
    };
    let children_val = obj.get("children");
    let is_dir = match children_val {
        None | Some(Value::Null) => false,
        Some(Value::Array(_)) => true,
        _ => return Err(format!("节点 {} 的 children 必须是数组或 null", name)),
    };

    let idx = out.len();
    let lower_name = name.to_lowercase();
    out.push(Node {
        id,
        name,
        lower_name,
        parent,
        children: Vec::new(),
        is_dir,
        path: path.clone(),
        preview: parse_preview(obj.get("preview")),
        raw: val.clone(),
    });

    if let Some(Value::Array(arr)) = children_val {
        let mut child_indices = Vec::new();
        for child in arr {
            let c = add_json_node(child, Some(idx), &path, out)?;
            child_indices.push(c);
        }
        out[idx].children = child_indices;
    }
    Ok(idx)
}

impl Arena {
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let arr = value.as_array().ok_or("JSON 输入顶层必须是数组")?;
        let mut nodes = Vec::new();
        let mut roots = Vec::new();
        for item in arr {
            let idx = add_json_node(item, None, "", &mut nodes)?;
            roots.push(idx);
        }
        Ok(Arena { nodes, roots })
    }

    pub fn from_paths(text: &str, delimiter: char) -> Self {
        let mut arena = Arena::default();
        let mut dir_map: HashMap<(Option<usize>, String), usize> = HashMap::new();
        let mut leaf_map: HashMap<(Option<usize>, String), usize> = HashMap::new();

        for raw_line in text.lines() {
            let line = raw_line.trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split(delimiter).filter(|p| !p.is_empty()).collect();
            if parts.is_empty() {
                continue;
            }
            let mut parent: Option<usize> = None;
            for seg in &parts[..parts.len() - 1] {
                let key = (parent, seg.to_string());
                let dir_idx = if let Some(&d) = dir_map.get(&key) {
                    d
                } else {
                    let idx = arena.nodes.len();
                    let path = match parent {
                        Some(p) => format!("{}/{}", arena.nodes[p].path, seg),
                        None => seg.to_string(),
                    };
                    arena.nodes.push(Node {
                        id: None,
                        name: seg.to_string(),
                        lower_name: seg.to_lowercase(),
                        parent,
                        children: Vec::new(),
                        is_dir: true,
                        path: path.clone(),
                        preview: None,
                        raw: serde_json::json!({ "name": seg, "path": path }),
                    });
                    match parent {
                        Some(p) => arena.nodes[p].children.push(idx),
                        None => arena.roots.push(idx),
                    }
                    dir_map.insert(key, idx);
                    idx
                };
                parent = Some(dir_idx);
            }
            let leaf_name = parts[parts.len() - 1];
            let leaf_key = (parent, leaf_name.to_string());
            if !leaf_map.contains_key(&leaf_key) {
                let idx = arena.nodes.len();
                let path = match parent {
                    Some(p) => format!("{}/{}", arena.nodes[p].path, leaf_name),
                    None => leaf_name.to_string(),
                };
                arena.nodes.push(Node {
                    id: None,
                    name: leaf_name.to_string(),
                    lower_name: leaf_name.to_lowercase(),
                    parent,
                    children: Vec::new(),
                    is_dir: false,
                    path: path.clone(),
                    preview: None,
                    raw: serde_json::json!({ "name": leaf_name, "path": path }),
                });
                match parent {
                    Some(p) => arena.nodes[p].children.push(idx),
                    None => arena.roots.push(idx),
                }
                leaf_map.insert(leaf_key, idx);
            }
        }
        arena
    }

    pub fn children_of(&self, dir: Option<usize>) -> Vec<usize> {
        match dir {
            Some(d) => self.nodes[d].children.clone(),
            None => self.roots.clone(),
        }
    }

    pub fn parent_dir(&self, dir: Option<usize>) -> Option<usize> {
        dir.and_then(|d| self.nodes[d].parent)
    }

    pub fn filter_indices(&self, indices: &[usize], query: &str) -> Vec<usize> {
        #[cfg(test)]
        FILTER_RUNS.with(|c| c.set(c.get() + 1));
        if query.is_empty() {
            return indices.to_vec();
        }
        let q: Vec<char> = query.chars().flat_map(|c| c.to_lowercase()).collect();
        indices
            .iter()
            .copied()
            .filter(|&i| {
                let mut ti = self.nodes[i].lower_name.chars();
                q.iter().all(|&qc| ti.any(|tc| tc == qc))
            })
            .collect()
    }

    pub fn id_of(&self, idx: usize) -> String {
        match &self.nodes[idx].id {
            Some(s) if !s.is_empty() => s.clone(),
            _ => self.nodes[idx].name.clone(),
        }
    }
}

#[cfg(test)]
thread_local! {
    static FILTER_RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub fn reset_filter_runs() {
    FILTER_RUNS.with(|c| c.set(0));
}

#[cfg(test)]
pub fn filter_runs() -> usize {
    FILTER_RUNS.with(|c| c.get())
}

pub fn matches_subseq(query: &str, target: &str) -> bool {
    let mut t_chars = target.chars().flat_map(|c| c.to_lowercase());
    for qc in query.chars().flat_map(|c| c.to_lowercase()) {
        if !t_chars.any(|tc| tc == qc) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_children_empty_array_is_dir_and_null_is_leaf() {
        let v = json!([
            { "name": "emptydir", "children": [] },
            { "name": "adir", "children": [{ "name": "leaf", "children": null }] },
            { "name": "plain", "extra": 42 }
        ]);
        let a = Arena::from_json(&v).unwrap();
        assert_eq!(a.roots.len(), 3);
        assert!(a.nodes[a.roots[0]].is_dir);
        assert!(a.nodes[a.roots[1]].is_dir);
        assert!(!a.nodes[a.roots[2]].is_dir);
        let adir = a.roots[1];
        assert_eq!(a.nodes[adir].children.len(), 1);
        let leaf = a.nodes[adir].children[0];
        assert!(!a.nodes[leaf].is_dir);
        assert_eq!(a.nodes[leaf].parent, Some(adir));
        assert_eq!(a.nodes[leaf].path, "adir/leaf");
        assert_eq!(a.nodes[a.roots[2]].raw["extra"], json!(42));
    }

    #[test]
    fn json_rejects_non_array_missing_name_and_bad_children() {
        assert!(Arena::from_json(&json!({"name": "x"})).is_err());
        assert!(Arena::from_json(&json!([{ "id": "1" }])).is_err());
        assert!(Arena::from_json(&json!([{ "name": "", "id": "1" }])).is_err());
        assert!(Arena::from_json(&json!([{ "name": "x", "children": "no" }])).is_err());
    }

    #[test]
    fn json_parses_preview_priority_and_coerces_values() {
        let v = json!([
            {
                "name": "card",
                "preview": {
                    "text": "ignored",
                    "sections": [
                        { "title": "凭据", "fields": [
                            { "label": "密码", "value": "pw", "secret": true },
                            { "label": "端口", "value": 10908 }
                        ] }
                    ]
                }
            },
            { "name": "empty-sections-with-text", "preview": { "sections": [], "text": "hello\nworld" } },
            { "name": "empty-preview", "preview": { "sections": [] } }
        ]);
        let a = Arena::from_json(&v).unwrap();
        match a.nodes[a.roots[0]].preview.as_ref().unwrap() {
            PreviewSpec::Sections(s) => {
                assert_eq!(s[0].fields[1].value, "10908");
                assert!(s[0].fields[0].secret);
                assert!(!s[0].fields[1].secret);
            }
            _ => panic!("expected sections"),
        }
        match a.nodes[a.roots[1]].preview.as_ref().unwrap() {
            PreviewSpec::Text(t) => assert_eq!(t, "hello\nworld"),
            _ => panic!("expected text"),
        }
        assert!(a.nodes[a.roots[2]].preview.is_none());
    }

    #[test]
    fn paths_builds_shared_dirs_custom_delimiter_and_dedups() {
        let a = Arena::from_paths("feature/auth/login\nfeature/auth/logout\nfeature/auth/login\nrootfile\n\n", '/');
        assert_eq!(a.roots.len(), 2);
        assert_eq!(a.nodes[a.roots[0]].name, "feature");
        assert!(a.nodes[a.roots[0]].is_dir);
        let feat = a.nodes[a.roots[0]].children[0];
        assert_eq!(a.nodes[feat].name, "auth");
        assert_eq!(a.nodes[feat].children.len(), 2);
        assert_eq!(a.nodes[a.nodes[feat].children[0]].path, "feature/auth/login");
        assert!(!a.nodes[a.roots[1]].is_dir);
        assert_eq!(a.nodes[a.roots[1]].raw["path"], serde_json::json!("rootfile"));

        let b = Arena::from_paths("a.b.c\na.b.d", '.');
        assert_eq!(b.nodes.len(), 4);
        assert_eq!(b.nodes[b.roots[0]].name, "a");
    }

    #[test]
    fn subsequence_filter_is_case_insensitive_and_preserves_order() {
        let a = Arena::from_json(&serde_json::json!([
            { "name": "Hand-China eip 10908" },
            { "name": "10-900-7" },
            { "name": "other" }
        ]))
        .unwrap();
        let filtered = a.filter_indices(&a.roots, "10908");
        assert_eq!(filtered, vec![a.roots[0]]);
        assert!(matches_subseq("hci", "Hand-China Item"));
        assert!(matches_subseq("", "anything"));
        assert!(!matches_subseq("xyz", "abc"));
        assert_eq!(a.id_of(a.roots[0]), "Hand-China eip 10908");
    }
}
