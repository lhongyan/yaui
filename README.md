# yaziui

`yaziui` 是一个通用的、yazi 风格 Miller 三栏层级选择器，内置带 vim 键位的预览栏（预览交互参考 flowus）。它从 `stdin` 读取树或路径数据，把界面渲染到 `/dev/tty`，选中后只把结果写到 `stdout`，因此可以安全地嵌在 shell 管道里。

它是一个**纯只读选择器**：本身不修改任何业务数据，选中什么、选中后做什么完全由外层命令决定。灵感来自 [yazi](https://github.com/sxyazi/yazi) 和 flowus 的预览交互。

仓库地址：<https://github.com/lhongyan/yaziui>

## 构建与安装

依赖 Rust 工具链（edition 2021）。

```bash
cargo build --release
install -m 755 target/release/yaziui ~/.local/bin/yaziui
```

确保 `~/.local/bin` 在你的 `PATH` 中，然后运行 `yaziui --help` 验证。

## 命令行参数与退出码

```text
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
```

| 参数 | 说明 |
| --- | --- |
| `--input-format <json\|paths>` | `stdin` 输入格式，默认 `json` |
| `--delimiter <字符>` | `paths` 模式的路径分隔符，默认 `/`（取参数值的第一个字符） |
| `-o` / `--output <json\|id\|name\|path>` | 选中退出时写到 `stdout` 的格式，默认 `json` |
| `--preview-cmd <命令>` | 外部预览命令，通过 `/bin/sh -c <cmd>` 执行；仅对无自带预览的叶子节点生效 |
| `--theme <名称>` | 配色主题：`gruvbox`（默认）、`tokyonight`、`onedark`、`catppuccin`（大小写不敏感） |
| `--no-icons` | 关闭 Nerd Font 图标，改用 `+` / `-` 等纯文本符号（适合无 Nerd Font 的远程终端） |
| `-h` / `--help` | 打印帮助并退出（退出码 `0`，不进入 TUI） |

### 界面与交互增强

- **三栏与图标**：整体圆角外框 + 单列分隔线、Powerline 半圆端点的「圆角胶囊」选中条、非聚焦栏文字自动变暗突出焦点列；终端宽度小于 80 列时自动收起左栏变为两栏（`h` 仍可返回上级），拉宽自动恢复三栏。
- **智能条目图标**：内置关键词自动匹配（邮箱 ``、Git/GitHub ``、SSH/服务器 ``、银行卡/支付 ``、普通目录 ``、文件 ``）；JSON 节点可选 `"icon"`（自定义图标字符）与 `"color"`（如 `"#fabd2f"`）字段可覆盖默认图标与颜色。
- **目录徽章与鼠标**：目录行右侧显示子项数量徽章；支持滚轮滚动、点击聚焦，以及鼠标双击列表项直接选中并输出（等价于按 `Enter`）。
- **过滤命中高亮**：`f` 过滤输入时，中栏命中子序列的字符实时高亮（未选中行橙色加粗、选中行黄色加粗下划线）。
- **lualine 风底栏**：两行状态/提示栏，显示彩色模式徽章（`NORMAL` / `PREVIEW` / `OP-Y` / `FILTER` / `SEARCH` / `VISUAL` / `HELP`）、Powerline 路径面包屑和彩色键帽快捷键提示。
- **which-key 风复制提示面板**：预览焦点下按 `y`（或普通模式下按 `g`）自动在底部弹出候选按键面板；继续输入 `i`、`a` 等前缀会实时缩小候选范围，`Esc` 取消操作即关闭面板。
- **复制反馈与字段复制提示**：光标在预览字段行时右侧显示 ` 复制` 提示；`yy` 复制成功（或失败）时右下角弹出圆角 Toast 浮窗（约 3 秒自动消失，不显示真实密码）。
- **内层分组圆角卡片与加载动画**：带 `preview.sections` 的详情卡片中，每个分组渲染成独立圆角小框（光标所在分组边框黄色高亮），不改变 `preview_lines` 逻辑行序与 vim 键位行为；外部 `--preview-cmd` 加载过程中预览区显示居中转动 Spinner（60ms 防抖之外仍可即时取消）。

注意：运行时必须把数据通过管道或重定向喂给 `stdin`（`stdin` 不能是终端 TTY，否则报参数/用法错误并以 `2` 退出）。数据读完后程序自动打开 `/dev/tty` 作为键盘输入与界面输出。

退出码约定：

- `0`：正常选中并把结果写入 `stdout`（末尾带一个换行符）。
- `130`：取消（列表焦点按 `q` / `Esc`、预览焦点按 `q`、任意时刻 `Ctrl+C` 等），`stdout` 不输出任何内容。
- `2`：CLI 参数错误或输入数据错误（如非法 JSON、非 UTF-8、`name` 缺失、无法打开 `/dev/tty` 等）。错误信息写到 `stderr`，`stdout` 为空，不进入 TUI。

## 输入格式

### `json`（默认）

`stdin` 为一个 JSON 数组，元素为节点对象：

```json
[
  {
    "id": "folder-work",
    "name": "工作邮箱",
    "children": [
      {
        "id": "bw-item-abc123",
        "name": "Hand-China eip 汉得邮箱 10908",
        "preview": {
          "sections": [
            {
              "title": "登录凭据",
              "fields": [
                { "label": "用户名", "value": "10908" },
                { "label": "密码", "value": "真实密码原文", "secret": true }
              ]
            }
          ]
        }
      }
    ]
  }
]
```

字段规则：

- `name`：显示名称，必填字符串（缺失、非字符串或空字符串会报错并以 `2` 退出）。
- `id`：可选字符串标识；缺省或为空时 `-o id` 回退为 `name`。
- `children`：**只要键存在且值是数组（包括空数组 `[]`），该节点就是目录**；键不存在或值为 `null` 时是叶子节点；其他类型报错（退出码 `2`）。目录节点的右侧预览自动显示子项计数与子项列表（子目录名带 `/` 前缀），目录自身的 `preview` 不生效。
- `preview`：叶子节点的自带预览，支持两种形式：
  - `sections`：`[{ "title": "...", "fields": [{ "label": "...", "value": "...", "secret": false }] }]`。
  - `text`：多行文本 / Markdown 字符串，原样按文本规则渲染。
  - 同时存在时优先渲染非空的 `sections`；仅当 `sections` 为非空数组或 `text` 为非空字符串时才算「有自带预览」（`sections: []` 或 `text: ""` 视为没有自带预览）。两者都没有且未传 `--preview-cmd` 时，默认用 JSON pretty-print 展示该节点原始 JSON。
- `secret: true` 的字段默认显示固定 8 个圆点 `••••••••`（不暴露密码长度），按 `.` 切换明文。所有字段行（`Field` 行）都保存原始 `field.value` 作为 `raw_value`。
- 节点上的其他任意额外字段都会原样保留，`-o json` 输出时不会丢失。

### `paths`

`stdin` 按行读取路径（支持 `\n` / `\r\n`，跳过全空白行），按 `--delimiter`（默认 `/`）切分路径段（空段忽略）自动建树：

- 不同行共享的前缀目录自动合并；完全相同的叶子路径去重；无分隔符的行直接成为根下的叶子（平铺列表）。
- 叶子的 `name` 是最后一个路径段；节点的完整路径 `path` 始终用 `/` 拼接（例如 `--delimiter .` 时 `a.b.c` 的 `path` 为 `a/b/c`）。

## 输出格式（`-o` / `--output`）

选中后在 `stdout` 输出一行（末尾带 `\n`）：

| 取值 | 输出内容 |
| --- | --- |
| `json` | `json` 模式：选中节点的原始 JSON 紧凑单行（额外字段保留）。`paths` 模式：自动生成的 `{"name":"...","path":"..."}` |
| `id` | 节点 `id`；未设置或为空时回退为 `name` |
| `name` | 节点显示名 `name` |
| `path` | 从根到该节点的完整路径（各层 `name` 用 `/` 拼接） |

## 性能设计

- **按需重绘（空闲零 CPU）**：主循环只在键盘/鼠标事件、窗口缩放、外部预览新结果、Spinner 帧推进、预览防抖到期或状态提示到期时重绘；完全空闲时使用阻塞式 `event::read()` 等待终端事件（crossterm 0.28 `poll` 不支持 `None` 超时），闲置 CPU 占用趋近于 `0%`。
- **中栏过滤缓存与预计算小写索引**：`Arena` 构建节点时预计算 `lower_name`；`App` 缓存当前中栏可见索引列表，普通光标移动直接读缓存不重复过滤；子序列匹配内层循环零堆分配。
- **过滤输入预览轻防抖**：`f` 过滤输入时列表选中态即时刷新，右侧详情预览做约 **25ms** 防抖后再重建；按 `Enter` 确认或 `Esc` 清空过滤会立即刷新预览。

## 外部预览 `--preview-cmd`

- 触发条件：高亮**叶子**节点且没有生效的自带 `preview`（目录节点始终显示子项列表；自带 `sections` / `text` 优先）。若提供了 `--preview-cmd` 但该节点已有自带预览，不会调用外部命令。
- 调用方式：`/bin/sh -c '<preview-cmd>'`，工作目录为启动 `yaziui` 时的当前目录。
- 标准输入：写入单行节点 JSON 并关闭 stdin；在原节点 JSON 基础上覆盖/补充 `"name"` 与 `"path"`（完整路径），因此可以直接用 `jq -r .path` 提取路径。
- 标准输出：作为预览文本渲染（自动识别代码围栏、标题、列表项），与自带预览一样支持全部 vim 预览键位。
- 防抖与并发：光标变化后 **60ms** 防抖才启动命令；启动新命令前会取消并杀掉旧的预览进程组，晚到的旧结果直接丢弃。
- 超时与错误行格式：外部命令结果会缓存在当前会话中（同一节点来回移动不会重复执行）。错误信息作为普通文本行直接显示在预览区：
  - 超过 **5 秒** 未完成：杀掉进程组，预览区显示文本行 `预览命令超时`（没有额外括号或前缀）。
  - 非零退出码：预览区显示消息 `预览命令退出码 <退出码>:` 加换行及 `stderr` 前 2000 个字符（去掉尾部换行）；被信号终止时退出码位置为 `signal`。
  - 进程启动/读取失败：显示 `预览命令启动失败: <原因>` 或 `预览命令读取输出失败: <原因>`。
  - 命令正常退出但无输出时，预览区显示一个空行。

## 键位

### 通用与列表焦点

| 键 | 行为 |
| --- | --- |
| `j` / `↓`、`k` / `↑` | 中栏下移 / 上移一项（到边界停止） |
| `h` / `←` | 返回上级目录（在根目录忽略；切换目录清空当前过滤） |
| `l` / `→` | 高亮目录时进入该目录；高亮叶子时聚焦右侧预览 |
| `Enter` / `o` | 输出当前高亮节点（按 `-o` 格式写 `stdout`）并以退出码 `0` 退出（中栏为空则提示不退出） |
| `Ctrl+p` | 在列表焦点与预览焦点之间切换 |
| `f` | 进入过滤输入：实时对中栏做大小写无关的子序列匹配并高亮命中字符；`Enter` 保留过滤并回到列表，`Esc` 清空过滤并回到列表，`Backspace` 删除字符 |
| `gg` / `G`（或 `Home` / `End`） | 跳到当前中栏首项 / 末项 |
| `.` | 切换 `secret` 字段明文 / 掩码显示 |
| `F` | 切换全屏预览（再按 `F` 恢复三栏与之前的焦点） |
| `~` / `F1` | 打开帮助浮层；再按 `Esc` / `q` / `~` / `F1` 关闭 |
| `q` / `Esc` | 取消并退出（退出码 `130`，无 `stdout` 输出；若有未确认的过滤输入，`Esc` 优先取消过滤） |
| `Ctrl+C` | 任意时刻立即取消退出（退出码 `130`） |
| 鼠标 | 滚轮滚动列表或预览；左键点击列表项移动高亮，点击右栏聚焦预览 |

### 预览焦点（vim 模式）

| 键 | 行为 |
| --- | --- |
| `Esc` | 普通模式下返回列表焦点（不退出程序）；在搜索/可视/yank 等待状态下先取消当前子状态回到预览普通模式 |
| 行首（列 0）按 `h` | 返回列表焦点（`←` 只移动光标不退出预览） |
| `q` | 普通模式下退出整个 TUI 且不输出（退出码 `130`）；可视模式下取消选区不退出 |
| `j` / `k`、`h` / `l`（或方向键） | 上下移动行、左右移动字符列（支持前置计数如 `3j`） |
| `0` / `^` / `$` | 行首 / 首个非空白字符 / 行尾 |
| `gg` / `G`（`{n}G`） / `End` / `Home` | 首行 / 末行（`{n}G` 跳第 n 行）/ 末行 / 首行 |
| `Ctrl+d` / `Ctrl+u`、`Ctrl+f` / `Ctrl+b`（或 `PageDown` / `PageUp`）、`J` / `K` | 半页下/上滚、整页下/上滚、光标向下/向上移 5 行（支持计数） |
| `/`、`n` / `N` | 输入搜索词（大小写敏感子串匹配），`Enter` 跳转（支持环绕），`Esc` 取消并还原光标；`n` / `N` 跳下一个 / 上一个匹配 |
| `.` | 切换 `secret` 字段明文 / 掩码 |
| `yy` | 复制当前行：**在字段行（含掩码行）复制纯字段值 `raw_value`**（不带 `label：` 前缀、不受掩码影响），其他行复制显示文本 |
| `yj` / `yk`、`yG` / `ygg` | 向下含下一行 / 向上含上一行（前置计数 `n` 时范围为当前行 ± n）、复制到末行 / 首行 |
| `gy`（按 `g` 再按 `y`，或按 `y` `g` `y`） | 两种按键顺序等价：复制全部预览行的显示文本（以 `\n` 连接），复制后光标位置不变 |
| `y}` / `y{`、`yip` / `yap` | 到下一/上一段落空行的范围复制、段落文本对象（`ip` 内部 / `ap` 含尾部空行） |
| `yic` / `yac`、`yis` / `yas` | 代码块（不含/含围栏）、小节（不含标题 / 含标题）文本对象；不在对应块内时回退到段落 |
| `yil` / `yal`、`yiw` / `yaw` | 列表项（当前项 / 含子级缩进延续）、单词（内 / 含尾随空白） |
| `v` / `V` | 字符可视 / 行可视；移动后按 `y` 复制选区（多行与可视复制使用当前 `display` 显示文本），按 `Esc` / `q`（或重复 `v`/`V`）取消 |

所有复制结果通过外部剪贴板命令写入系统剪贴板，按以下顺序探测第一个可用的命令：

1. `pbcopy`（在 `PATH` 中找到即可）
2. `wl-copy`（需设置 `WAYLAND_DISPLAY` 且在 `PATH` 中找到）
3. `xclip -selection clipboard`（需设置 `DISPLAY` 且在 `PATH` 中找到）
4. `xsel -ib`（需设置 `DISPLAY` 且在 `PATH` 中找到）

都找不到时状态栏会短暂提示复制失败（`未找到剪贴板命令（pbcopy/wl-copy/xclip/xsel）`）。复制成功提示只显示标签与字符数（如 `已复制 [密码]（12 字符）`），绝不把秘密内容写进状态栏或日志。预览行按逻辑单行渲染（不软换行）。

## 管道使用示例

以下命令均可直接复制到终端运行（需要先构建并安装，或把 `yaziui` 替换为 `./target/release/yaziui`）：

Git 分支选择（`paths` 模式下带 `/` 的分支名会按 `/` 分层展示；`-o name` 输出末段名，想拿完整分支名改用 `-o path`）：

```bash
git branch --format='%(refname:short)' | yaziui --input-format paths -o name
```

`fd` 找文件 + 外部 `sed` 预览（预览只截取前 200 行；若安装了 `bat` 可换成 `bat --color=always`）：

```bash
fd -t f | yaziui --input-format paths --preview-cmd 'jq -r .path | xargs -r sed -n "1,200p"' -o path
# 安装 bat 时的替代写法（行数不限于 200 行）：
# fd -t f | yaziui --input-format paths --preview-cmd 'jq -r .path | xargs -r bat --color=always --style=plain' -o path
```

`pass` 密码库条目路径选择（`-o name` 输出末段名；若条目有子目录前缀、想拿完整条目路径，把 `-o name` 换成 `-o path`）：

```bash
find ~/.password-store -name '*.gpg' | sed 's|.*\.password-store/||; s|\.gpg$||' | yaziui --input-format paths -o name
```

## Bitwarden 用法

随仓库提供两个示例（位于 `examples/`，可用 `YAZIUI_BIN` 环境变量指定 `yaziui` 路径）：

- `examples/bitwarden.py`：把 `bw list items` 与 `bw list folders` 转成 `yaziui` 的树形 JSON。按文件夹分组（无文件夹归入「无文件夹」），条目卡片包含「登录凭据」（用户名、密码、网址、TOTP 提示）、「备注」「自定义字段」，密码与 `type == 1`（隐藏）的自定义字段标记 `secret: true` 默认掩码显示。支持 `--from-stdin` 从标准输入读 `{"items": [...], "folders": [...]}` 做离线转换。
- `examples/bw-copy.sh`：两步交互选择并复制指定字段。

### 方式 A：一步选条目

要求当前 shell 中 `bw` 已解锁（若 `bw status` 显示 `locked`，先执行 `export BW_SESSION=$(bw unlock --raw)`；如需刷新保险库先跑 `bw sync`）：

```bash
python3 examples/bitwarden.py | yaziui -o id
```

选中条目后 `stdout` 输出条目 `id`（即 Bitwarden item id）。例如把密码直接送入剪贴板而不打印到终端（macOS 可把 `xclip -selection clipboard` 换成 `pbcopy`；想交互选择字段推荐直接用方式 B）：

```bash
item_id="$(python3 examples/bitwarden.py | yaziui -o id)" && [ -n "$item_id" ] && bw get password "$item_id" | xclip -selection clipboard
```

### 方式 B：两步选条目 + 选字段复制

```bash
bash examples/bw-copy.sh
```

流程：先检查 `bw status`（若 `locked` 会调用 `bw unlock --raw` 获取会话，未登录则报错退出）→ 第一步用 `yaziui` 选条目 → 第二步列出该条目实际存在的字段（`密码` / `用户名` / `TOTP 动态码` / `网址` / `备注`）再用一次 `yaziui` 选择 → 用 `bw get password|username|totp`（网址、备注从 JSON 提取）取值并复制到剪贴板（优先 `pbcopy`；设置 `WAYLAND_DISPLAY` 时其次 `wl-copy`；设置 `DISPLAY` 时其次 `xclip -selection clipboard`、`xsel -ib`）。找不到剪贴板命令时向 `stderr` 输出固定错误提示并以退出码 `1` 结束，不会把字段值打印到 `stdout` 或终端。按 `Esc`/`q` 取消某一步会直接结束且不复制。

也可以给脚本起个别名（示例，不加进任何自动配置）：

```bash
alias bwp='bash ~/Apps/yaziui/examples/bw-copy.sh'
```

## 测试

```bash
cargo test --offline
python3 tests/test_bitwarden_example.py -v
```

- `cargo test` 运行 Rust 单元测试、`TestBackend` 渲染快照测试（掩码、卡片分组、三栏布局等）以及基于 Unix PTY 的端到端集成测试（真实伪终端下按键、输出与退出码、掩码下复制真值等）。
- `python3 tests/test_bitwarden_example.py -v` 仅用 Python 标准库 `unittest` 测试 Bitwarden 转换脚本的卡片分组、`secret` 标记与 `--from-stdin` CLI JSON 输出，不访问真实 Bitwarden 保险库。

## License

仓库暂未附带 `LICENSE` 文件（未指定开源许可证）。仓库地址：<https://github.com/lhongyan/yaziui>
