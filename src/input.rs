use crate::model::Arena;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputFormat {
    Json,
    Jsonl,
    Tsv,
    Paths,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Json,
    Id,
    Name,
    Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeName {
    Gruvbox,
    TokyoNight,
    OneDark,
    Catppuccin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub input_format: InputFormat,
    pub delimiter: char,
    pub output_format: OutputFormat,
    pub preview_cmd: Option<String>,
    pub theme: ThemeName,
    pub no_icons: bool,
    pub key_cols: Option<Vec<usize>>,
    pub header: bool,
    pub name_field: Option<String>,
    pub group_field: Option<String>,
    pub multi: bool,
    pub stream: bool,
    pub help: bool,
}

impl Default for Cli {
    fn default() -> Self {
        Cli {
            input_format: InputFormat::Json,
            delimiter: '/',
            output_format: OutputFormat::Json,
            preview_cmd: None,
            theme: ThemeName::Gruvbox,
            no_icons: false,
            key_cols: None,
            header: false,
            name_field: None,
            group_field: None,
            multi: false,
            stream: false,
            help: false,
        }
    }
}

pub const HELP_TEXT: &str = "\
yaui - yazi-style hierarchical TUI selector

Usage: cmd | yaui [OPTIONS]

Options:
  --input-format <json|jsonl|tsv|paths>
                               Input format on stdin (default: json)
  --delimiter <char>           Path separator for paths mode (default: /)
  --key-cols <1,2,...>         tsv only: 1-based columns forming hierarchy (default: col 1)
  --header                     tsv only: first row is header names for card field labels
  --name-field <key>           jsonl only: field used as item name (default name/title/id)
  --group-field <key>          jsonl only: group items into dirs by this field's value
  --multi                      Multi-select: Tab marks/unmarks items, Enter outputs all marked lines
  --stream                     Stream lines from stdin into UI as they arrive (paths/tsv/jsonl only)
  -o, --output <json|id|name|path>
                               Format of selected node printed to stdout (default: json)
  --preview-cmd <cmd>          External preview command; receives node JSON on stdin
  --theme <name>               Palette: gruvbox | tokyonight | onedark | catppuccin (default: gruvbox)
  --no-icons                   Disable Nerd Font icons (plain ASCII/text fallbacks)
  -h, --help                   Print this help

Exit codes: 0 = selected, 130 = cancelled, 2 = invalid input/args
";

pub fn parse_cli(args: &[String]) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-h" | "--help" => cli.help = true,
            "--input-format" => {
                i += 1;
                let val = args.get(i).ok_or("--input-format 缺少参数")?;
                cli.input_format = match val.as_str() {
                    "json" => InputFormat::Json,
                    "jsonl" => InputFormat::Jsonl,
                    "tsv" => InputFormat::Tsv,
                    "paths" => InputFormat::Paths,
                    _ => return Err(format!("未知 input-format: {}", val)),
                };
            }
            "--key-cols" => {
                i += 1;
                let val = args.get(i).ok_or("--key-cols 缺少参数")?;
                let mut cols = Vec::new();
                for part in val.split(',') {
                    let p = part.trim();
                    let c: usize = p.parse().map_err(|_| format!("--key-cols 非法列号: {}", p))?;
                    if c == 0 {
                        return Err("--key-cols 列号从 1 开始（不支持 0）".to_string());
                    }
                    cols.push(c);
                }
                if cols.is_empty() {
                    return Err("--key-cols 不能为空".to_string());
                }
                cli.key_cols = Some(cols);
            }
            "--header" => cli.header = true,
            "--name-field" => {
                i += 1;
                let val = args.get(i).ok_or("--name-field 缺少参数")?;
                if val.is_empty() {
                    return Err("--name-field 不能为空".to_string());
                }
                cli.name_field = Some(val.clone());
            }
            "--group-field" => {
                i += 1;
                let val = args.get(i).ok_or("--group-field 缺少参数")?;
                if val.is_empty() {
                    return Err("--group-field 不能为空".to_string());
                }
                cli.group_field = Some(val.clone());
            }
            "--delimiter" => {
                i += 1;
                let val = args.get(i).ok_or("--delimiter 缺少参数")?;
                cli.delimiter = val.chars().next().ok_or("--delimiter 不能为空")?;
            }
            "-o" | "--output" => {
                i += 1;
                let val = args.get(i).ok_or("--output 缺少参数")?;
                cli.output_format = match val.as_str() {
                    "json" => OutputFormat::Json,
                    "id" => OutputFormat::Id,
                    "name" => OutputFormat::Name,
                    "path" => OutputFormat::Path,
                    _ => return Err(format!("未知 output 格式: {}", val)),
                };
            }
            "--preview-cmd" => {
                i += 1;
                let val = args.get(i).ok_or("--preview-cmd 缺少参数")?;
                cli.preview_cmd = Some(val.clone());
            }
            "--theme" => {
                i += 1;
                let val = args.get(i).ok_or("--theme 缺少参数")?;
                cli.theme = match val.to_ascii_lowercase().as_str() {
                    "gruvbox" => ThemeName::Gruvbox,
                    "tokyonight" => ThemeName::TokyoNight,
                    "onedark" => ThemeName::OneDark,
                    "catppuccin" => ThemeName::Catppuccin,
                    _ => return Err(format!("未知主题: {}（可选 gruvbox/tokyonight/onedark/catppuccin）", val)),
                };
            }
            "--no-icons" => cli.no_icons = true,
            "--multi" => cli.multi = true,
            "--stream" => cli.stream = true,
            _ => return Err(format!("未知参数: {}", a)),
        }
        i += 1;
    }
    if (cli.key_cols.is_some() || cli.header) && cli.input_format != InputFormat::Tsv {
        return Err("--key-cols / --header 仅用于 --input-format tsv".to_string());
    }
    if (cli.name_field.is_some() || cli.group_field.is_some()) && cli.input_format != InputFormat::Jsonl {
        return Err("--name-field / --group-field 仅用于 --input-format jsonl".to_string());
    }
    if cli.stream && cli.input_format == InputFormat::Json {
        return Err("--stream 仅支持 paths / tsv / jsonl 行式输入".to_string());
    }
    Ok(cli)
}

pub fn parse_input(format: InputFormat, delimiter: char, bytes: &[u8]) -> Result<Arena, String> {
    let mut cli = Cli::default();
    cli.input_format = format;
    cli.delimiter = delimiter;
    parse_input_with(&cli, bytes)
}

pub fn parse_input_with(cli: &Cli, bytes: &[u8]) -> Result<Arena, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "stdin 不是有效的 UTF-8 文本".to_string())?;
    match cli.input_format {
        InputFormat::Json => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Err("stdin 为空，需要 JSON 节点数组".to_string());
            }
            let value: serde_json::Value =
                serde_json::from_str(trimmed).map_err(|e| format!("JSON 解析失败: {}", e))?;
            Arena::from_json(&value)
        }
        InputFormat::Paths => Ok(Arena::from_paths(text, cli.delimiter)),
        InputFormat::Tsv => {
            let kc0: Vec<usize> = cli
                .key_cols
                .as_ref()
                .map(|cols| cols.iter().filter(|&&c| c > 0).map(|&c| c - 1).collect())
                .unwrap_or_default();
            Ok(Arena::from_tsv(text, &kc0, cli.header))
        }
        InputFormat::Jsonl => Arena::from_jsonl(text, cli.name_field.as_deref(), cli.group_field.as_deref()),
    }
}

pub fn format_output(arena: &Arena, idx: usize, fmt: OutputFormat) -> String {
    let node = &arena.nodes[idx];
    match fmt {
        OutputFormat::Json => serde_json::to_string(&node.raw).unwrap_or_else(|_| "{}".to_string()),
        OutputFormat::Id => arena.id_of(idx),
        OutputFormat::Name => node.name.clone(),
        OutputFormat::Path => node.path.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn cli_defaults_and_overrides() {
        let c = parse_cli(&[]).unwrap();
        assert_eq!(c.input_format, InputFormat::Json);
        assert_eq!(c.delimiter, '/');
        assert_eq!(c.output_format, OutputFormat::Json);
        assert!(!c.help);

        let c = parse_cli(&args(&[
            "--input-format", "paths", "--delimiter", ".", "-o", "path", "--preview-cmd", "cat",
        ]))
        .unwrap();
        assert_eq!(c.input_format, InputFormat::Paths);
        assert_eq!(c.delimiter, '.');
        assert_eq!(c.output_format, OutputFormat::Path);
        assert_eq!(c.preview_cmd.as_deref(), Some("cat"));

        assert!(parse_cli(&args(&["--help"])).unwrap().help);
        assert!(parse_cli(&args(&["-h"])).unwrap().help);
        assert!(parse_cli(&args(&["--unknown"])).is_err());
        assert!(parse_cli(&args(&["-o", "bad"])).is_err());
        assert!(parse_cli(&args(&["-o"])).is_err());
        assert!(parse_cli(&args(&["--input-format", "yaml"])).is_err());
        assert!(parse_cli(&args(&["--delimiter", ""])).is_err());
    }

    #[test]
    fn input_parses_json_and_rejects_invalid() {
        let a = parse_input(InputFormat::Json, '/', br#"[{"id":"x","name":"n"}]"#).unwrap();
        assert_eq!(a.roots.len(), 1);
        assert!(parse_input(InputFormat::Json, '/', b"not json").is_err());
        assert!(parse_input(InputFormat::Json, '/', b"{}").is_err());
        assert!(parse_input(InputFormat::Json, '/', &[0xff, 0xfe]).is_err());

        let b = parse_input(InputFormat::Paths, '/', b"a/b\na/c\r\n").unwrap();
        assert_eq!(b.nodes.len(), 3);
    }

    #[test]
    fn output_formats_match_contract() {
        let a = Arena::from_json(&json!([{
            "id": "bw-1", "name": "邮箱", "extra": "keep",
            "preview": { "sections": [{ "title": "s", "fields": [{ "label": "l", "value": "v" }] }] }
        }]))
        .unwrap();
        let idx = a.roots[0];
        assert_eq!(format_output(&a, idx, OutputFormat::Id), "bw-1");
        assert_eq!(format_output(&a, idx, OutputFormat::Name), "邮箱");
        assert_eq!(format_output(&a, idx, OutputFormat::Path), "邮箱");
        let out = format_output(&a, idx, OutputFormat::Json);
        assert!(!out.contains('\n'));
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["extra"], json!("keep"));
        assert_eq!(v["id"], json!("bw-1"));

        let b = Arena::from_paths("dir/sub/item", '/');
        let leaf = b.roots[0];
        let leaf = b.nodes[leaf].children[0];
        let leaf = b.nodes[leaf].children[0];
        assert_eq!(format_output(&b, leaf, OutputFormat::Path), "dir/sub/item");
        let v: serde_json::Value =
            serde_json::from_str(&format_output(&b, leaf, OutputFormat::Json)).unwrap();
        assert_eq!(v["path"], json!("dir/sub/item"));
        assert_eq!(v["name"], json!("item"));
    }

    #[test]
    fn theme_cli_parsing_and_defaults() {
        assert_eq!(parse_cli(&[]).unwrap().theme, ThemeName::Gruvbox);
        assert_eq!(parse_cli(&args(&["--theme", "tokyonight"])).unwrap().theme, ThemeName::TokyoNight);
        assert_eq!(parse_cli(&args(&["--theme", "ONEDARK"])).unwrap().theme, ThemeName::OneDark);
        assert_eq!(parse_cli(&args(&["--theme", "catppuccin"])).unwrap().theme, ThemeName::Catppuccin);
        assert!(parse_cli(&args(&["--theme", "solarized"])).is_err());
        assert!(parse_cli(&args(&["--theme"])).is_err());
    }

    #[test]
    fn tsv_and_jsonl_cli_and_parse_with() {
        let c = parse_cli(&args(&["--input-format", "tsv", "--key-cols", "1,2", "--header"])).unwrap();
        assert_eq!(c.input_format, InputFormat::Tsv);
        assert_eq!(c.key_cols.as_deref(), Some(&[1usize, 2][..]));
        assert!(c.header);
        assert_eq!(parse_cli(&args(&["--key-cols", "1"])).unwrap_err().contains("仅用于"), true);
        assert_eq!(parse_cli(&args(&["--input-format", "tsv", "--key-cols", "0"])).is_err(), true);
        assert_eq!(parse_cli(&args(&["--input-format", "tsv", "--key-cols", "a"])).is_err(), true);
        assert_eq!(parse_cli(&args(&["--input-format", "tsv", "--name-field", "x"])).is_err(), true);
        assert_eq!(parse_cli(&args(&["--name-field", "app"])).is_err(), true);
        assert_eq!(parse_cli(&args(&["--input-format", "jsonl", "--name-field", "app", "--group-field", "ns"])).is_ok(), true);

        let t = parse_input_with(&c, b"ns\tpod\timg\nns1\tp1\tnginx\n").unwrap();
        let ns = t.roots[0];
        let pod = t.nodes[ns].children[0];
        assert_eq!(format_output(&t, pod, OutputFormat::Path), "ns1/p1");
        assert_eq!(format_output(&t, pod, OutputFormat::Name), "p1");
        let raw_arr: serde_json::Value = serde_json::from_str(&format_output(&t, pod, OutputFormat::Json)).unwrap();
        assert_eq!(raw_arr[2], serde_json::json!("nginx"));

        let cj = parse_cli(&args(&["--input-format", "jsonl", "--name-field", "app"])).unwrap();
        let a = parse_input_with(&cj, b"{\"app\":\"svc\",\"password\":\"p\"}\n").unwrap();
        assert_eq!(format_output(&a, a.roots[0], OutputFormat::Name), "svc");
        let raw_obj: serde_json::Value = serde_json::from_str(&format_output(&a, a.roots[0], OutputFormat::Json)).unwrap();
        assert_eq!(raw_obj["password"], serde_json::json!("p"));
    }

    #[test]
    fn multi_and_stream_cli_flags() {
        let c = parse_cli(&args(&["--input-format", "paths", "--multi", "--stream"])).unwrap();
        assert!(c.multi && c.stream);
        assert!(parse_cli(&args(&["--stream"])).is_err()); // json default not allowed
        assert!(parse_cli(&args(&["--input-format", "tsv", "--stream", "--multi"])).is_ok());
        assert!(parse_cli(&args(&["--input-format", "jsonl", "--stream"])).is_ok());
    }
}
