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

fn jsonl_field_value(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) if s.is_empty() => None,
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Array(arr) => {
            if arr.iter().all(|x| matches!(x, Value::String(_) | Value::Number(_) | Value::Bool(_))) {
                Some(arr.iter().map(value_as_string).collect::<Vec<_>>().join(", "))
            } else {
                serde_json::to_string(arr).ok()
            }
        }
        Value::Object(_) => serde_json::to_string(v).ok(),
    }
}

fn is_secret_key(key: &str) -> bool {
    let l = key.to_lowercase();
    l.contains("password") || l.contains("passwd") || l.contains("token") || l.contains("secret") || l.contains("apikey") || l.contains("api_key")
}

fn pick_name_key(obj: &serde_json::Map<String, Value>, name_field: Option<&str>) -> Option<String> {
    if let Some(nf) = name_field {
        if let Some(v) = obj.get(nf).and_then(jsonl_field_value) {
            if !v.is_empty() {
                return Some(nf.to_string());
            }
        }
    }
    for candidate in ["name", "title", "id"] {
        if let Some(v) = obj.get(candidate).and_then(jsonl_field_value) {
            if !v.is_empty() {
                return Some(candidate.to_string());
            }
        }
    }
    None
}

impl Arena {
    pub(crate) fn push_custom_node(
        &mut self,
        parent: Option<usize>,
        id: Option<String>,
        name: String,
        is_dir: bool,
        preview: Option<PreviewSpec>,
        raw: Value,
    ) -> usize {
        let lower_name = name.to_lowercase();
        let path = match parent {
            Some(p) => format!("{}/{}", self.nodes[p].path, name),
            None => name.clone(),
        };
        let idx = self.nodes.len();
        self.nodes.push(Node {
            id,
            name,
            lower_name,
            parent,
            children: Vec::new(),
            is_dir,
            path,
            preview,
            raw,
        });
        match parent {
            Some(p) => self.nodes[p].children.push(idx),
            None => self.roots.push(idx),
        }
        idx
    }

    pub fn from_tsv(text: &str, key_cols: &[usize], header: bool) -> Arena {
        // key_cols are 0-based indices here; default first column
        let kc: Vec<usize> = if key_cols.is_empty() { vec![0] } else { key_cols.to_vec() };
        let max_kc = *kc.iter().max().unwrap_or(&0);
        let mut arena = Arena::default();
        let mut dir_map: HashMap<(Option<usize>, String), usize> = HashMap::new();
        let mut header_names: Vec<String> = Vec::new();
        let mut saw_header = false;

        for raw_line in text.lines() {
            let line = raw_line.trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            let cells: Vec<&str> = line.split('\t').collect();
            if header && !saw_header {
                header_names = cells.iter().map(|s| s.to_string()).collect();
                saw_header = true;
                continue;
            }
            if cells.len() <= max_kc {
                continue; // skip short/footer lines
            }
            let segs: Vec<String> = kc.iter().map(|&i| cells[i].to_string()).collect();
            if segs.iter().any(|s| s.trim().is_empty()) {
                continue;
            }
            let mut parent: Option<usize> = None;
            for seg in &segs[..segs.len() - 1] {
                let key = (parent, seg.clone());
                let dir_idx = if let Some(&d) = dir_map.get(&key) {
                    d
                } else {
                    let d = arena.push_custom_node(parent, None, seg.clone(), true, None, serde_json::json!({}));
                    // fix raw path after full path known
                    let p = arena.nodes[d].path.clone();
                    arena.nodes[d].raw = serde_json::json!({"name": seg, "path": p});
                    dir_map.insert(key, d);
                    d
                };
                parent = Some(dir_idx);
            }
            let mut fields = Vec::new();
            for (col, cell) in cells.iter().enumerate() {
                if kc.contains(&col) {
                    continue;
                }
                let label = header_names
                    .get(col)
                    .filter(|s| !s.trim().is_empty())
                    .cloned()
                    .unwrap_or_else(|| format!("字段{}", col + 1));
                fields.push(Field { label, value: cell.to_string(), secret: false });
            }
            let preview = if fields.is_empty() { None } else { Some(PreviewSpec::Sections(vec![Section { title: "详情".to_string(), fields }])) };
            let raw = Value::Array(cells.iter().map(|c| Value::String(c.to_string())).collect());
            let leaf_name = segs.last().cloned().unwrap_or_default();
            arena.push_custom_node(parent, None, leaf_name, false, preview, raw);
        }
        arena
    }

    pub fn from_jsonl(text: &str, name_field: Option<&str>, group_field: Option<&str>) -> Result<Arena, String> {
        let mut arena = Arena::default();
        let mut group_dirs: HashMap<String, usize> = HashMap::new();
        let mut line_no = 0usize;

        for raw_line in text.lines() {
            let line = raw_line.trim_end_matches('\r').trim();
            if line.is_empty() {
                continue;
            }
            line_no += 1;
            let val: Value = serde_json::from_str(line).map_err(|e| format!("JSONL 第 {} 行不是合法 JSON: {}", line_no, e))?;
            let obj = val.as_object().ok_or_else(|| format!("JSONL 第 {} 行必须是 JSON 对象", line_no))?;

            let parent = if let Some(gf) = group_field {
                let gname = obj.get(gf).map(value_as_string).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "未分组".to_string());
                if let Some(&d) = group_dirs.get(&gname) {
                    Some(d)
                } else {
                    let d = arena.push_custom_node(None, None, gname.clone(), true, None, serde_json::json!({"name": gname}));
                    group_dirs.insert(gname, d);
                    Some(d)
                }
            } else {
                None
            };

            Self::add_jsonl_node(&mut arena, &val, parent, name_field, line_no)?;
        }
        Ok(arena)
    }

    fn add_jsonl_node(arena: &mut Arena, val: &Value, parent: Option<usize>, name_field: Option<&str>, line_no: usize) -> Result<usize, String> {
        let obj = val.as_object().ok_or_else(|| format!("JSONL 第 {} 行节点必须是 JSON 对象", line_no))?;
        let chosen_key = pick_name_key(obj, name_field);
        let name = chosen_key
            .as_ref()
            .and_then(|k| obj.get(k))
            .and_then(jsonl_field_value)
            .unwrap_or_else(|| format!("#{}", line_no));
        let id = obj.get("id").and_then(jsonl_field_value).filter(|s| !s.is_empty());

        let children_arr = match obj.get("children") {
            None | Some(Value::Null) => None,
            Some(Value::Array(arr)) => Some(arr.clone()),
            _ => return Err(format!("JSONL 第 {} 行 children 必须是数组或 null", line_no)),
        };
        let is_dir = children_arr.is_some();

        let preview = match parse_preview(obj.get("preview")) {
            Some(p) => Some(p),
            None => {
                let mut fields = Vec::new();
                for (k, v) in obj {
                    if k == "children" || k == "preview" || Some(k) == chosen_key.as_ref() {
                        continue;
                    }
                    if let Some(value) = jsonl_field_value(v) {
                        let secret = is_secret_key(k);
                        fields.push(Field { label: k.clone(), value, secret });
                    }
                }
                if fields.is_empty() { None } else { Some(PreviewSpec::Sections(vec![Section { title: "详情".to_string(), fields }])) }
            }
        };

        let idx = arena.push_custom_node(parent, id, name, is_dir, preview, val.clone());
        if let Some(ch) = children_arr {
            let mut child_idxs = Vec::new();
            for child in &ch {
                let c = Self::add_jsonl_node(arena, child, Some(idx), name_field, line_no)?;
                child_idxs.push(c);
            }
            arena.nodes[idx].children = child_idxs;
        }
        Ok(idx)
    }
}

pub struct TreeBuilder {
    format: crate::input::InputFormat,
    delimiter: char,
    tsv_kc0: Vec<usize>,
    tsv_header: bool,
    tsv_saw_header: bool,
    header_names: Vec<String>,
    name_field: Option<String>,
    group_field: Option<String>,
    dir_map: HashMap<(Option<usize>, String), usize>,
    group_dirs: HashMap<String, usize>,
    line_no: usize,
}

impl TreeBuilder {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        format: crate::input::InputFormat,
        delimiter: char,
        key_cols_0based: Vec<usize>,
        tsv_header: bool,
        name_field: Option<String>,
        group_field: Option<String>,
    ) -> Self {
        TreeBuilder {
            format,
            delimiter,
            tsv_kc0: if key_cols_0based.is_empty() { vec![0] } else { key_cols_0based },
            tsv_header,
            tsv_saw_header: false,
            header_names: Vec::new(),
            name_field,
            group_field,
            dir_map: HashMap::new(),
            group_dirs: HashMap::new(),
            line_no: 0,
        }
    }

    pub fn push_line(&mut self, arena: &mut Arena, raw_line: &str) -> Result<(), String> {
        let line = raw_line.trim_end_matches(['\r', '\n']);
        match self.format {
            crate::input::InputFormat::Paths => {
                if line.trim().is_empty() {
                    return Ok(());
                }
                let parts: Vec<&str> = line.split(self.delimiter).filter(|p| !p.is_empty()).collect();
                if parts.is_empty() {
                    return Ok(());
                }
                let mut parent: Option<usize> = None;
                for seg in &parts[..parts.len() - 1] {
                    let key = (parent, seg.to_string());
                    let dir_idx = if let Some(&d) = self.dir_map.get(&key) {
                        d
                    } else {
                        let d = arena.push_custom_node(parent, None, seg.to_string(), true, None, serde_json::json!({}));
                        let p = arena.nodes[d].path.clone();
                        arena.nodes[d].raw = serde_json::json!({"name": seg, "path": p});
                        self.dir_map.insert(key, d);
                        d
                    };
                    parent = Some(dir_idx);
                }
                let leaf_name = parts[parts.len() - 1];
                let leaf_path = match parent {
                    Some(p) => format!("{}/{}", arena.nodes[p].path, leaf_name),
                    None => leaf_name.to_string(),
                };
                arena.push_custom_node(parent, None, leaf_name.to_string(), false, None, serde_json::json!({"name": leaf_name, "path": leaf_path}));
                Ok(())
            }
            crate::input::InputFormat::Tsv => {
                if line.trim().is_empty() {
                    return Ok(());
                }
                let cells: Vec<&str> = line.split('\t').collect();
                if self.tsv_header && !self.tsv_saw_header {
                    self.header_names = cells.iter().map(|s| s.to_string()).collect();
                    self.tsv_saw_header = true;
                    return Ok(());
                }
                let max_kc = *self.tsv_kc0.iter().max().unwrap_or(&0);
                if cells.len() <= max_kc {
                    return Ok(());
                }
                let segs: Vec<String> = self.tsv_kc0.iter().map(|&i| cells[i].to_string()).collect();
                if segs.iter().any(|s| s.trim().is_empty()) {
                    return Ok(());
                }
                let mut parent: Option<usize> = None;
                for seg in &segs[..segs.len() - 1] {
                    let key = (parent, seg.clone());
                    let dir_idx = if let Some(&d) = self.dir_map.get(&key) {
                        d
                    } else {
                        let d = arena.push_custom_node(parent, None, seg.clone(), true, None, serde_json::json!({}));
                        let p = arena.nodes[d].path.clone();
                        arena.nodes[d].raw = serde_json::json!({"name": seg, "path": p});
                        self.dir_map.insert(key, d);
                        d
                    };
                    parent = Some(dir_idx);
                }
                let mut fields = Vec::new();
                for (col, cell) in cells.iter().enumerate() {
                    if self.tsv_kc0.contains(&col) {
                        continue;
                    }
                    let label = self
                        .header_names
                        .get(col)
                        .filter(|s| !s.trim().is_empty())
                        .cloned()
                        .unwrap_or_else(|| format!("字段{}", col + 1));
                    fields.push(Field { label, value: cell.to_string(), secret: false });
                }
                let preview = if fields.is_empty() { None } else { Some(PreviewSpec::Sections(vec![Section { title: "详情".to_string(), fields }])) };
                let raw = Value::Array(cells.iter().map(|c| Value::String(c.to_string())).collect());
                arena.push_custom_node(parent, None, segs.last().cloned().unwrap_or_default(), false, preview, raw);
                Ok(())
            }
            crate::input::InputFormat::Jsonl => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    return Ok(());
                }
                self.line_no += 1;
                let val: Value = serde_json::from_str(trimmed).map_err(|e| format!("流式 JSONL 第 {} 条不是合法 JSON: {}", self.line_no, e))?;
                let obj = val.as_object().ok_or_else(|| format!("流式 JSONL 第 {} 条必须是 JSON 对象", self.line_no))?;
                let parent = if let Some(ref gf) = self.group_field {
                    let gname = obj.get(gf.as_str()).map(value_as_string).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "未分组".to_string());
                    if let Some(&d) = self.group_dirs.get(&gname) {
                        Some(d)
                    } else {
                        let d = arena.push_custom_node(None, None, gname.clone(), true, None, serde_json::json!({"name": gname}));
                        self.group_dirs.insert(gname, d);
                        Some(d)
                    }
                } else {
                    None
                };
                Arena::add_jsonl_node(arena, &val, parent, self.name_field.as_deref(), self.line_no)?;
                Ok(())
            }
            crate::input::InputFormat::Json => Err("--stream 不支持嵌套 json 数组，请使用 paths / tsv / jsonl".to_string()),
        }
    }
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

    #[test]
    fn tsv_hierarchy_header_fields_and_short_rows() {
        let t = "NS\tNAME\tIMAGE\tSTATUS\nns1\tpod-a\tnginx:1\trunning\nns1\tpod-b\tredis:7\tok\nns2\tpod-c\tbusybox\tok\nfooter-line\n";
        let a = Arena::from_tsv(t, &[0, 1], true); // key cols 0,1 (0-based)
        assert_eq!(a.roots.len(), 2);
        let ns1 = a.roots[0];
        assert_eq!(a.nodes[ns1].name, "ns1");
        assert!(a.nodes[ns1].is_dir);
        assert_eq!(a.nodes[ns1].children.len(), 2);
        let pod_a = a.nodes[ns1].children[0];
        assert!(!a.nodes[pod_a].is_dir);
        assert_eq!(a.nodes[pod_a].path, "ns1/pod-a");
        match a.nodes[pod_a].preview.as_ref().unwrap() {
            PreviewSpec::Sections(s) => {
                assert_eq!(s[0].fields.len(), 2);
                assert_eq!(s[0].fields[0].label, "IMAGE");
                assert_eq!(s[0].fields[0].value, "nginx:1");
                assert_eq!(s[0].fields[1].label, "STATUS");
            }
            _ => panic!("expected sections"),
        }
        // raw json output is original cells array
        assert_eq!(a.nodes[pod_a].raw[0], serde_json::json!("ns1"));

        // without header labels fall back to 字段N, default key col 0 only
        let b = Arena::from_tsv("g\tval\nx\ty", &[], false);
        assert_eq!(b.roots.len(), 2);
        match b.nodes[b.roots[0]].preview.as_ref().unwrap() {
            PreviewSpec::Sections(s) => assert_eq!(s[0].fields[0].label, "字段2"),
            _ => panic!("expected sections"),
        }
    }

    #[test]
    fn jsonl_groups_fields_secret_mask_and_original_raw() {
        let jl = "{\"ns\":\"prod\",\"app\":\"api\",\"image\":\"nginx\",\"token\":\"tok123\"}\n{\"ns\":\"dev\",\"app\":\"web\",\"image\":\"busybox\"}\n";
        let a = Arena::from_jsonl(jl, Some("app"), Some("ns")).unwrap();
        assert_eq!(a.roots.len(), 2);
        let prod = a.nodes[a.roots[0]].children[0];
        assert_eq!(a.nodes[prod].name, "api");
        assert_eq!(a.nodes[prod].path, "prod/api");
        assert_eq!(a.nodes[prod].raw["ns"], serde_json::json!("prod"));
        match a.nodes[prod].preview.as_ref().unwrap() {
            PreviewSpec::Sections(s) => {
                assert!(s[0].fields.iter().all(|f| f.label != "app"), "name field excluded from card");
                let tok = s[0].fields.iter().find(|f| f.label == "token").unwrap();
                assert!(tok.secret);
            }
            _ => panic!("expected sections"),
        }
        // malformed line returns error with line number
        assert!(Arena::from_jsonl("{\"a\":1}\nbad-json", None, None).is_err());
        // non-object line errors
        assert!(Arena::from_jsonl("[1,2]", None, None).is_err());
    }

    #[test]
    fn tree_builder_incremental_matches_batch() {
        let lines = ["a/b/1", "a/b/2", "c/3"];
        let mut arena = Arena::default();
        let mut tb = TreeBuilder::new(crate::input::InputFormat::Paths, '/', vec![], false, None, None);
        for l in lines {
            tb.push_line(&mut arena, l).unwrap();
        }
        let batch = Arena::from_paths("a/b/1\na/b/2\nc/3", '/');
        assert_eq!(arena.roots.len(), batch.roots.len());
        assert_eq!(arena.nodes.len(), batch.nodes.len());

        let jl1 = "{\"ns\":\"p\",\"app\":\"x\"}\n";
        let jl2 = "{\"ns\":\"q\",\"app\":\"y\"}\n";
        let mut a2 = Arena::default();
        let mut tb2 = TreeBuilder::new(crate::input::InputFormat::Jsonl, '/', vec![], false, Some("app".into()), Some("ns".into()));
        tb2.push_line(&mut a2, jl1).unwrap();
        tb2.push_line(&mut a2, jl2).unwrap();
        assert_eq!(a2.roots.len(), 2);
        assert!(tb2.push_line(&mut a2, "bad").is_err());
    }

    #[test]
    fn tree_builder_strips_lf_and_crlf() {
        let mut a = Arena::default();
        let mut tb = TreeBuilder::new(crate::input::InputFormat::Paths, '/', vec![], false, None, None);
        tb.push_line(&mut a, "grp/item-a\n").unwrap();
        tb.push_line(&mut a, "grp/item-b\r\n").unwrap();
        let grp = a.roots[0];
        assert_eq!(a.nodes[a.nodes[grp].children[0]].name, "item-a");
        assert_eq!(a.nodes[a.nodes[grp].children[1]].name, "item-b");
        assert_eq!(format!("{}", a.nodes[a.nodes[grp].children[1]].name), "item-b");
    }
}
