use crate::model::Arena;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputFormat {
    Json,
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
            help: false,
        }
    }
}

pub const HELP_TEXT: &str = "\
yaziui - yazi-style hierarchical TUI selector

Usage: cmd | yaziui [OPTIONS]

Options:
  --input-format <json|paths>  Input format on stdin (default: json)
  --delimiter <char>           Path separator for paths mode (default: /)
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
                    "paths" => InputFormat::Paths,
                    _ => return Err(format!("未知 input-format: {}", val)),
                };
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
            _ => return Err(format!("未知参数: {}", a)),
        }
        i += 1;
    }
    Ok(cli)
}

pub fn parse_input(format: InputFormat, delimiter: char, bytes: &[u8]) -> Result<Arena, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "stdin 不是有效的 UTF-8 文本".to_string())?;
    match format {
        InputFormat::Json => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Err("stdin 为空，需要 JSON 节点数组".to_string());
            }
            let value: serde_json::Value =
                serde_json::from_str(trimmed).map_err(|e| format!("JSON 解析失败: {}", e))?;
            Arena::from_json(&value)
        }
        InputFormat::Paths => Ok(Arena::from_paths(text, delimiter)),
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
}
