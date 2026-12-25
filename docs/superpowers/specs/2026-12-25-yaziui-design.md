# yaziui 设计文档

日期：2026-12-25
状态：已确认设计定稿

## 1. 定位与目标

`yaziui` 是一个通用、独立的终端三栏（Miller Columns）层级浏览与选择器，交互形式参考 `yazi` 与用户自研的 `flowus`。它本身不绑定密码、笔记等任何具体业务：外部程序把「类似目录结构的树数据」通过管道传给 `yaziui`，`yaziui` 负责三栏浏览、右侧预览（支持 vim 普通/可视模式复制）和最终选中结果输出。

核心原则：

- **纯选择器（fzf 式解耦）**：选中节点后退出，将结果写入 `stdout`；如何处理结果（复制密码、打开文件等）由外部脚本决定。预览窗格内的 vim yank 仅作为查看时的剪贴板便利，不改变 stdout 契约。
- **两种输入模式**：`json`（富分组卡片、字段级脱敏）与 `paths`（纯文本路径行直接接，兼容大多数 CLI）。
- **启动快、光标移动零延迟**：内存树渲染；仅可选外部 `--preview-cmd` 会起子进程，且有防抖和取消机制。

非目标（YAGNI，首版不做）：

- 不做文件/业务的增删改、重命名、同步等写操作。
- 不做通用模糊打分排序引擎（过滤保持原顺序，只做大小写无关子序列过滤）。
- 不支持 `Ctrl+v` 块可视选择（支持 `v` 字符可视、`V` 行可视）。
- 不在 TUI 内嵌 Bitwarden 或任何第三方 API 协议；Bitwarden 接入作为仓库自带的外部适配脚本提供。

## 2. 技术栈与工程位置

- 语言与库：Rust（edition 2021），`ratatui = "0.29.0"`、`crossterm = "0.28.1"`、`serde`（derive）、`serde_json`、`unicode-width = "0.2"`、`libc`（仅 Unix `dup2` 重定向 stdin 使用）。
- 剪贴板复制：通过外部系统命令实现，不引 C 库依赖。依次检测：`pbcopy`（macOS）→ `wl-copy`（存在 `WAYLAND_DISPLAY` 且可执行）→ `xclip -selection clipboard`（`DISPLAY` 存在且可执行）→ `xsel -ib`。找不到命令时底部状态栏提示复制失败原因。
- 本地源码目录：`~/Apps/yaziui`，独立 git 仓库（`main` 分支），后续可推送 GitHub 公开仓库 `lhongyan/yaziui`。
- release profile：`opt-level = 2`、`lto = "thin"`、`strip = true`（与 `flowus` 一致）。

## 3. 命令行接口

程序名：`yaziui`

| 参数 | 说明 |
| --- | --- |
| `--input-format <json\|paths>` | stdin 输入格式，默认 `json` |
| `--delimiter <字符>` | `paths` 模式的路径分隔符，默认 `/`（首字符生效） |
| `-o` / `--output <json\|id\|name\|path>` | 选中退出时 stdout 的输出格式，默认 `json` |
| `--preview-cmd <命令>` | 可选外部预览命令；当节点无自带 `preview` 时调用 |
| `-h` / `--help` | 打印帮助并退出（不进入 TUI） |

退出码约定（对齐 fzf）：

- `0`：正常选中并输出结果（含 `--output` 正常写入 stdout）。
- `130`：按 `q`、`Esc`（无未清过滤/搜索状态可退时）或 `Ctrl+C` 取消，stdout 不输出任何内容。
- `2`：输入解析失败、stdin 不是合法数据或 CLI 参数错误（错误信息写 stderr，不进入 TUI）。

## 4. 数据格式与建树规则

### 4.1 `json` 模式输入（默认）

stdin 为一个 JSON 数组，元素为节点对象：

```json
{
  "id": "bw-item-abc123",
  "name": "Hand-China eip 汉得邮箱 10908",
  "children": null,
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
```

字段规则：

- `name`（必填，字符串）：显示名称。缺失或空字符串时若输入为对象则报错退出码 `2`。
- `id`（可选，字符串）：节点标识。`--output id` 时若缺失则退回使用 `name`。
- `children`（可选）：**只要 `children` 键存在且为数组，就视为目录节点（允许空数组 `[]` 表示空目录）**；键不存在或为 `null` 时为叶子节点。空目录可以进入，中栏显示为空。
- `preview`（可选对象）支持两种形式：
  - `sections`：数组，元素为 `{ "title": 字符串, "fields": [ { "label": 字符串, "value": 字符串, "secret": 布尔可选默认 false } ] }`。
  - `text`：字符串，多行文本/Markdown 原样展示。
  - 若 `sections` 与 `text` 同时存在，优先渲染 `sections`。
  - **自带 preview 生效判定**：仅当 `sections` 存在且为非空数组，或 `text` 存在且为非空字符串时才算「自带 preview」；`sections: []` 或 `text: ""` 视为无自带 preview，走外部 `--preview-cmd` 或默认 JSON 美化预览。
- 除上述已知键外，节点上允许存在任意额外字段，解析时原样保留整段节点原始 `serde_json::Value`（`--output json` 和预览行定位均不丢失用户塞入的数据）。

目录节点的右侧预览：显示该目录的子项列表（名称逐行列出，前缀 `/` 表示子目录、无前缀表示叶子），顶部附子项计数（如 `共 12 项（5 个目录）`）。

### 4.2 `paths` 模式输入

- stdin 按行读取（`\n` 分隔，去掉行尾 `\r`），跳过全空白行；每行作为一条路径字符串。
- 按 `--delimiter`（默认 `/`）切分路径段（空段跳过），自动构建目录树；不同行共享前缀目录自动合并。
- 叶子的 `name` 为最后一个路径段；节点的完整路径 `path` 为从根拼接的路径段字符串（例如 `feature/auth/login`）。
- 没有分隔符的单行名字（如 `nginx-1`）直接成为根下的叶子（平铺列表）。
- 完全相同的重复路径去重，只保留一个叶子。

### 4.3 `--output` 输出内容

- `json`：`json` 模式输出选中节点的原始 `serde_json::Value` 紧凑单行 JSON（保证 stdout 单行，若原始字符串含换行由 JSON 转义）。`paths` 模式输出自动生成的节点 JSON：`{"name": ..., "path": ...}`。
- `id`：`id` 字符串（缺省退回 `name`）+ `\n`。
- `name`：`name` 字符串 + `\n`。
- `path`：从根到该节点的完整路径字符串（各层 `name` 用 `/` 拼接；`paths` 模式即 `path` 字段）+ `\n`。

## 5. 三栏 Miller Columns 导航与过滤

### 5.1 状态模型

- `stack`：当前所在目录的引用栈（根虚拟目录为栈底）。栈顶即「当前目录」。
- `sel`：中栏（当前目录过滤后的可见列表）中的高亮下标；切换目录后重置为 `0`（或保持与历史访问一致的合理位置，首版统一重置为 `0`）。
- 可见三栏：
  - 左栏：当前目录的父目录的可见子项（即 `stack` 栈顶下一级目录），其中高亮显示当前所在目录。若当前就在根目录，左栏显示根层级的父级占位（空栏带标题 `Root`）。
  - 中栏：当前目录的可见子项列表（应用当前栏过滤后的结果），高亮下标 `sel`。
  - 右栏：中栏高亮项的预览（若它是目录显示其子项预览列表，若是叶子显示详情卡片或外部命令预览）。
- 面包屑标题：顶部或底部状态栏显示当前路径（如 `/ 工作邮箱`）。

### 5.2 列表焦点键位

| 键 | 行为 |
| --- | --- |
| `j` / `↓`、`k` / `↑` | 中栏下移 / 上移一项（支持前置计数，如 `5j`；到边界停止不环绕） |
| `h` / `←` | 返回上级目录（当前目录弹栈，左栏同步刷新；已在根则忽略） |
| `l` / `→` | 在中栏高亮目录上进入该目录（压栈，中栏更新为该目录子项）；在中栏高亮叶子上聚焦第三栏预览 |
| `Enter` / `o` | 选中当前中栏高亮节点，按 `--output` 写 stdout 并退出（退出码 `0`） |
| `Ctrl+p` | 切换列表焦点与第三栏预览焦点（焦点切到预览时光标位于预览首行或上次预览位置） |
| `f` | 进入当前栏过滤模式：底部出现输入框，输入实时过滤中栏列表（大小写无关子序列匹配，保持原顺序），`Enter` 确认保留过滤回到列表，`Esc` 清空过滤回到列表 |
| `gg` / `G`（`Home` / `End`） | 跳到当前栏首项 / 末项 |
| `.` | 切换预览中 `secret` 字段显示明文或掩码（列表焦点与预览焦点均可按） |
| `F` | 切换全屏预览（隐藏左中栏只显示右栏预览；再按恢复三栏；若从列表焦点按 `F` 进入全屏，再按 `F` 回到列表焦点） |
| `~` / `F1` | 弹出帮助浮层列出键位（按 `Esc`、`q`、`~` 或 `F1` 关闭，其余按键忽略） |
| `q` | 退出不输出（退出码 `130`；有未确认的过滤输入时优先取消过滤输入） |
| `Esc` | 有未确认的过滤输入则取消过滤输入；否则退出不输出（退出码 `130`） |
| `Ctrl+C` | 任何时候立即退出不输出（退出码 `130`） |

鼠标：支持滚轮上下滚动当前焦点列表/预览，鼠标点击某栏切换焦点并将点击项设为高亮项（点击预览区可聚焦预览）。

清空时机：执行 `h`/`l` 切换目录后清空当前栏过滤字符串；普通 `j/k` 移动不清除过滤。

## 6. 预览渲染与 `raw_value` 行模型

预览内部统一用 `Vec<PreviewLine>` 表达，供 UI 渲染和 vim 状态机共同消费：

```text
PreviewLine {
  display: String,              // 实际显示（含掩码状态）的纯文本（不含 ANSI）
  raw_value: Option<String>,    // 仅字段行（label-value）有值 = 字段原始 value；其他行为 None
  kind: LineKind,               // SectionTitle | Field | CodeFence | CodeLine | Heading | ListItem | Blank | Text
}
```

- `sections` 卡片渲染规则（用于生成 `PreviewLine` 序列）：
  - 第一行：节点 `name`（标题行，`kind = Text` 但按标题样式着色），第二行：文件夹信息（若调用方传入顶层元信息可省略，首版卡片第二行直接空行分隔）。
  - 每个分组生成一行分组标题 `── <title> ──`（`kind = SectionTitle`），其后按 `fields` 顺序每个字段一行 `<label>：<value>`（`kind = Field`），字段 `secret == true` 且当前未开启明文时 `<value>` 显示为 `••••••••`（固定 8 个圆点，不暴露密码长度），`raw_value` 始终保存原始 `value`；`secret == false` 字段显示原值。统一规则：**所有 `Field` 行（即 `fields` 数组里的字段行）`raw_value` 都设为 `field.value`**，因此 `yy` 在任何字段行上都复制纯字段值而不带 `label：` 前缀；多行复制命令与可视选择统一使用 `display` 显示文本（见下文各命令规则）。
  - 多行字段 `value`：若字段 `value` 含换行（如多行备注），第一行带 `<label>：` 前缀生成 `Field` 行，后续各行作为普通文本行展示（后续行 `raw_value = None`、`kind = Text`）；在该字段主行按 `yy` 即可复制完整多行 `value`。
  - 分组之间插入一个空行（`kind = Blank`）提升卡片可读性。
- `text` 预览转 `PreviewLine`：
  - 按 `\n` 切行，状态机识别围栏代码块（行首去掉前导空格后以 ```` ``` ```` 或 `~~~` 开头切换，围栏行 `kind = CodeFence`，块内行 `kind = CodeLine`）；`#` 开头为 `Heading`；以 `- `/`* `/`+ ` 或数字加 `. ` 开头为 `ListItem`；空行 `Blank`；其余 `Text`。
  - 所有行 `raw_value = None`。
- 无自带 `preview` 且未传 `--preview-cmd`：默认生成纯文本 JSON 美化预览（`serde_json` pretty 打印），按普通 `Text`/`Blank` 行处理，支持全部 vim 操作。
- 预览渲染 UI 使用 `ratatui` `Paragraph`（可开启 wrap），行号列默认不显示（保持卡片干净），当前 vim 光标行整行反色/底色高亮；`v`/`V` 可视选区用另一高亮色渲染。

## 7. 第三栏 vim 模式（预览焦点）

进入方式：在叶子按 `l`/`→`、任意列表焦点按 `Ctrl+p`、鼠标点击右栏。退出预览焦点回列表：按 `Esc` 或在行首（列光标为 0）按 `h`/`←`。

状态机（`vim.rs` 纯逻辑，输入为行数组切片、当前状态与按键，输出状态变更或 yank 文本）：

- 光标位置：行号 `line`（usize）+ 字符列 `col`（**按 Unicode 字符索引而非字节索引**，切片一律通过 `.chars()` 转换，杜绝 CJK/emoji 越界 panic；水平滚动偏移按 `unicode-width` 计算）。
- 普通模式键位：
  - `j/k`：上下移动行（支持前置数字计数，如 `3j`、`12k`）；`gg` 首行、`{数字}G` 跳指定行（无数字 `G` 跳末行）。
  - `h/l`：左右移动字符光标（`h` 在行首无 operator pending 时退出预览焦点回列表，对齐 `flowus` 习惯）。
  - `0` / `^` / `$`：行首 / 首个非空白字符 / 行尾。
  - `Ctrl+d` / `Ctrl+u`：向下 / 向上半页滚动（页高取预览区可视高度的一半）；`Ctrl+f` / `Ctrl+b`、`PageDown` / `PageUp`：向下 / 向上整页滚动；大写 `J` / `K`：视图向下 / 向上滚动 5 行（光标跟随夹在可视区内）。
  - `/`：进入页内搜索输入，底部输入普通字符串（大小写敏感子串匹配，不支持正则语法），`Enter` 从当前光标位置向后（含当前光标处）找首个匹配并退出输入（找不到再环绕从头找），`Esc` 取消并保留原光标；`n` / `N` 从当前光标后 / 前跳下一个 / 上一个匹配，找不到时环绕到全文另一端继续找，全篇无匹配不移动光标并在状态栏短暂提示「无匹配」。
  - `.`：切换 `secret` 显示明文/掩码（切换后重建行文本，保持当前行号与尽量接近的列）。
  - `gy`：yank 全部预览显示文本（`display` 各行以 `\n` 拼接）。
- `y` 操作符（进入 `OperatorPending(y)`，支持 `y`/`g`/`i`/`a` 组合序列，按 `Esc` 取消 pending 回到普通模式，非法序列清空 pending 不执行复制）：
  - 多行范围复制统一使用各行 `display` 以 `\n` 拼接（字段行显示为 `label：value`，掩码状态跟随当前开关），保证多行可读；仅 `yy` 在单个字段行上复制纯 `raw_value`。除特别说明末尾带换行的规则外，`y` 结果不加末尾换行。
  - `yy`：若当前行 `raw_value` 为 `Some(v)`（字段行），yank `v` 原文（不带 label、掩码状态下也是真实密码）；否则 yank 当前行 `display`。
  - `yj` / `yk`：yank 当前行与下一行 / 上一行（2 行按文档顺序 `\n` 拼接；若已在首/末行则仅当前行 1 行）。
  - `yG` / `ygg`：yank 当前行到末行 / 首行（含当前行）。
  - `y}` / `y{`：yank 当前位置到下一个段落空行（不含该空行）/ 上一个段落空行（不含该空行）之间的行（含当前行，区间按行号升序排列）。
  - 段落文本对象（`ip` / `ap` 通用规则）：`ip` 为光标所在连续非 `Blank` 且非 `SectionTitle` 的行块（`SectionTitle` 视为段落边界）；若光标本身在 `Blank` 行上，`ip` 为当前连续 `Blank` 行块。`ap` 在 `ip` 范围末尾追加紧邻的一个 `Blank` 行（若末尾没有紧邻 `Blank` 行则不追加）。
  - `yip` / `yap`：按上述 `ip` / `ap` 范围 yank。
  - `yic` / `yac`：代码块定义为由一对 `CodeFence` 行包夹的区间（结束围栏之前没有配对围栏时以文档末尾为界；光标位于开围栏行归属该块开头，位于闭围栏行归属该块结尾，取包含光标的最内层块）。`yic` yank 开闭围栏之间的所有行（去掉尾部空行），`yac` yank 含开闭围栏在内的所有行。光标不在任何代码块区间内时回退到 `ip` / `ap` 段落范围。
  - `yis` / `yas`：小节范围定义：取光标所在小节标题 `s`（光标上方最近的 `SectionTitle` 行；若光标上方没有 `SectionTitle` 则视为整个文档无小节头，回退到 `ip`/`ap`），下一节标题 `next`（下一个 `SectionTitle` 下标，无则为 `lines.len()`）。`yis` 范围为 `[s+1, next)` 去掉尾部 `Blank` 行；`yas` 范围为 `[s, next)`（含标题与尾部空行，但不包含下一节标题）。
  - `yil` / `yal`：当前行 `kind` 为 `ListItem` 时，`yil` yank 当前行 `display`；`yal` 额外向下包含紧随的行，直到遇到下一个非缩进/同级缩进的 `ListItem`、`Heading`、`SectionTitle` 或 `Blank` 行为止（判断标准：列表项前导空格数大于当前项前导空格数的延续行纳入；非列表项且不以空格开头的行不纳入）。当前行不是 `ListItem` 时 `yil`/`yal` 均回退为 `yy` 的文本规则（单行）。
  - `yiw` / `yaw`：单词字符定义为非空白且不属于中英文标点（`！？，。；：、“”‘’（）《》【】!?,;:"'()[]{}<>`）的字符。`yiw` yank 光标所在单词字符连续段（光标在分隔符上时 yank 该光标下的单个非空白字符）；`yaw` yank 同一单词段连同其后紧邻的空白字符（不含换行符）。
- 预览焦点下其他退出键：`q` 在预览普通/搜索非输入状态下退出整个 TUI（不输出结果，退出码 `130`，对齐 `flowus` 的 `q` 退出习惯）；`Ctrl+C` 任何时候立即退出不输出。
- 可视模式：
  - `v`：字符可视（进入时记录锚点 `(line, col)`，移动 `h/j/k/l/0/^/$/gg/G` 及计数改变光标，按 `y` 复制选区内字符文本后退出可视回到普通模式，光标落在选区起点：单行取子串，跨行取首行从锚点到行尾、中间整行、末行从行首到光标列，以字面 `\n` 拼接显示文本，末尾不加换行；按 `Esc`、`v` 或 `q` 取消可视并留在预览普通模式）。
  - `V`：行可视（整行选区，`j/k`/`gg/G` 等移动扩展行范围，`y` 复制选区行 `display` 以字面 `\n` 拼接并在末尾保留一个换行符，随后退出可视回到普通模式，光标落在选区起始行；按 `Esc`、`V` 或 `q` 取消可视并留在预览普通模式）。
yank 反馈：复制成功后底部状态栏显示短暂提示（3 秒后自动清除），格式如 `已复制 [密码]（16 字符）` 或 `已复制 4 行`，**绝不把真实密码文本显示到状态栏或日志里**。未选中内容为空时不调用剪贴板命令并提示「无可复制内容」。

外部预览文本同样走同一套 `PreviewLine`（按 `text` 分类规则转 `LineKind`），因此 vim 模式对所有来源预览行为一致。

## 8. 外部预览命令（`--preview-cmd`）协议

- 触发条件：高亮节点不满足第 4.1 节「自带 preview 生效判定」时调用。若节点自带 `preview` 则不执行外部命令（自带内容优先）。
- 调用方式：`/bin/sh -c <preview-cmd>`。
- 标准输入：写入选中节点的 JSON 对象单行字符串并关闭 stdin。该 JSON 在原节点对象基础上合并/覆盖一个 `"path"` 键（值为当前节点完整路径），保证至少包含 `name` 与 `path`。
- 标准输出：作为右侧预览文本（按 `text` 规则渲染）。
- 防抖与并发控制：
  - 光标变化后 **60ms** 才启动新命令（防抖期内再次移动则重置计时）。
  - 新命令启动前杀死上一次仍在运行的外部预览子进程（`child.kill()` 并回收），并为每次请求分配递增序号，晚到的旧结果直接丢弃。
  - 单次外部命令超时 **5 秒**强制杀死，预览区显示 `[预览命令超时]`；非零退出码在预览区显示退出码与 stderr 前 2000 字符。
  - 外部命令工作目录为启动 `yaziui` 时的当前工作目录。

## 9. 管道模式下的终端 I/O 分离

为支持 `cmd | yaziui | consumer`：

1. 启动后先解析 CLI 参数；若进入 TUI（非 `--help`），先把 stdin 完整读到 EOF 并解析数据。
2. Unix 下打开 `/dev/tty`（读写），用 `libc::dup2` 将 tty 的 fd 复制到标准输入 fd `0`；crossterm 事件读取随后即从 tty 读取键盘输入。
3. ratatui 的 `CrosstermBackend` 写到 `/dev/tty` 打开的独立 `File` 句柄（而不是 `stdout`），`stdout` 始终保持给用户输出最终结果。
4. 进入 alternate screen、raw mode、隐藏光标；退出时（包括 panic hook 与正常返回/错误路径）恢复光标、离开 alternate screen、关闭 raw mode，最后才把选中结果 `writeln!` 到 `stdout` 并 flush。
5. 若 stdin 是 tty（未通过管道传数据）且未提供任何文件参数，首版不支持交互式空 stdin 输入，报错退出码 `2` 并提示用 `cmd | yaziui` 方式运行（YAGNI：不单独做文件参数读取，stdin 或管道文件重定向 `< file.json` 均可，文件重定向时 stdin 也是普通文件非 tty，可读完后 `dup2` tty，因此文件重定向同样可用）。

## 10. 模块划分

源码位于 `~/Apps/yaziui/src/`，保持各模块单一职责：

| 文件 | 职责 |
| --- | --- |
| `model.rs` | `Node`（保留原始 `Value`）、`children`/`preview` 解析、`path` 计算、从 `paths` 行建树、过滤子序列匹配函数 |
| `input.rs` | CLI 参数解析、stdin 读取、JSON 数组与 paths 行校验与转换 |
| `preview.rs` | `PreviewLine` / `LineKind` 模型；`sections` 与 `text` 到 `PreviewLine` 的构建（含掩码开关）；外部 `--preview-cmd` 子进程调度、防抖计时、取消与超时 |
| `vim.rs` | 纯逻辑 vim 状态机（`Normal` / `OperatorPending` / `VisualChar` / `VisualLine` / `SearchInput` 状态、计数、移动、`yy` 真值规则与各文本对象范围计算、选区范围计算、输出 yank 文本） |
| `app.rs` | 三栏 Miller 导航状态（`stack`、`sel`、每列可见列表缓存、过滤输入状态、焦点 `List`/`Preview`、全屏状态、帮助浮层状态、vim 实例与预览缓存），协调按键路由与剪贴板调用 |
| `ui.rs` | ratatui 布局（三栏比例 25% / 35% / 40%，窄终端降级最小宽度保护；全屏预览 100%）、当前行与可视选区高亮、顶部/底部状态栏、过滤/搜索输入框、帮助浮层 |
| `clipboard.rs` | 跨平台剪贴板命令检测与写入（stdin 管道传值、带超时/错误返回），不打印敏感内容 |
| `tty.rs` | stdin 重定向到 `/dev/tty`、终端初始化与恢复封装（含 panic hook 恢复） |
| `main.rs` | 入口：读取输入 -> 建模型 -> 初始化 tty/终端 -> 运行 app 事件循环 -> 恢复终端 -> 按退出码输出结果 |

外部事件循环：crossterm `poll(Duration::from_millis(20))` 非阻塞轮询键盘/鼠标/resize 事件，同时检查预览外部命令的后台结果 channel 与 60ms 防抖到期、3 秒状态提示过期重绘。

## 11. 错误处理与隐私

- stdin 非法 JSON / JSON 非数组 / 节点缺 `name` / `children` 类型不是数组或 null：进入 TUI 前报错写 stderr，退出码 `2`。
- `--preview-cmd` 失败不影响主列表操作，仅在预览区展示失败信息。
- 剪贴板命令执行失败：状态栏提示失败原因，不崩溃、不影响继续浏览。
- 掩码秘密不进入 panic 日志或错误信息；`items` 只在内存中保留（不落地临时 JSON 文件到磁盘）。外部预览命令 stdin 传完整节点 JSON 属于调用方主动授权的行为。

## 12. 测试策略

1. **单元测试（`cargo test`）**：
   - `model.rs`：JSON 解析（`children: []` 空目录判定、`children: null`/缺失为叶子、`preview.sections` 与 `text` 优先级、`secret` 默认值、额外字段保留）；paths 建树（共享前缀合并、`--delimiter` 自定义、空段跳过、重复行去重、`path` 计算）；过滤子序列匹配大小写无关与顺序保持。
   - `preview.rs`：`sections` 卡片 `PreviewLine` 生成（`raw_value` 对 Field 行设置真值、其他行为 None；掩码开关切换 `display` 但 `raw_value` 不变）；多行字段处理；`text` 代码围栏/标题/列表分类。
   - `vim.rs`（重点覆盖）：
     - 计数移动（`3j`、`12G`）、边界不越界、UTF-8 中文字符列移动不 panic；
     - 字段行 `yy` 在掩码状态下也返回真实 `value`、非字段行 `yy` 返回显示文本；
     - `yj/yk/yG/ygg/yip/yap/yic/yac（含无代码块回退）/yis/yas/yil/yal/yiw/yaw` 的典型边界；
     - `v` 字符可视与 `V` 行可视移动与 `y` 结果、Esc 取消、`q` 仅退出可视；
     - `/` 与 `n/N` 搜索（含跨行后环绕、整篇无匹配不移动光标并提示的行为）。
   - `input.rs`：CLI 参数组合解析、错误退出码映射。
2. **渲染快照测试（ratatui `TestBackend`）**：构造包含空目录、嵌套目录、带 `sections` 和 `secret` 字段叶子的数据，验证三栏列宽比例、面包屑、掩码字符显示、可视高亮不 panic。
3. **集成测试（PTY）**：使用 Rust 测试或 Python `pty` 子进程跑编译后的 `yaziui`：stdin 管道喂入 JSON 树，模拟键盘发送 `j`、叶子 `l` 聚焦预览、`yy`（配合临时 PATH 中的假 `xclip` 接收剪贴板内容并落临时测试文件供断言）以及 `Enter` 输出选中节点，断言 stdout 只有结果 JSON、退出码为 `0`，终端转义序列正常恢复。
4. **端到端实测**：编译后用 Bitwarden 示例适配脚本拉取真实 `bw` 数据，人工/半自动验证三栏浏览、`10908` 过滤、右栏卡片与 vim yank 行为（测试中不打印真实密码明文）。

## 13. 随附示例脚本（`examples/`）

1. `examples/bitwarden.py`（Python 3 标准库，无第三方依赖）：
   - 读取 stdin 或直接调用 `bw list items` + `bw list folders`（默认直接调 `bw`，复用当前会话环境）；
   - 转成 `yaziui` `json` 树：顶层按文件夹名称建目录节点（无文件夹归入 `无文件夹` 目录），条目为叶子节点，`id` 设为 Bitwarden item id，`name` 为条目 `name`；
   - `preview.sections` 包含：`登录凭据`（`用户名`、`密码`（`secret: true`）、`网址` 各非空时列出）、`备注`（非空时作为 `备注` 分组的文本字段，value 为完整备注）、`自定义字段`（映射 `fields`：`type == 1` 标记 `secret: true`，其余原值；boolean 转 `true/false`）；TOTP 非空时在 `登录凭据` 下加一条说明字段（不在预览内直接生成动态码以避免每行调 `bw`，由适配器输出后脚本处理或首版不支持从预览直接生成 TOTP——**明确首版示例脚本不提供 TOTP 预览值，README 说明如需复制 TOTP 可在选中后由外层脚本执行 `bw get totp <id>`**）。
   - 输出到 stdout 供管道给 `yaziui`。
2. `examples/bw-copy.sh`（bash 包装示例）：演示完整工作流——`bitwarden.py | yaziui -o id` 拿到选中的 Bitwarden item id，然后在外层小菜单（`fzf` 或再次调用 `yaziui --input-format json`）让用户选 `密码/用户名/TOTP/网址` 并复制到剪贴板，说明「yaziui 纯选择器 + 外层脚本决定动作」的标准用法。
3. README.md：安装（`cargo build --release` 复制到 `~/.local/bin/yaziui`）、CLI 参数、键位表、两种输入模式 JSON schema 说明、与 Git/fd/pass/kubectl 的一行管道示例、Bitwarden 接入教程、与 `flowus` 的关系说明。

## 14. 已明确不做的后续可选项（记录备查）

- `Ctrl+v` 字符块可视选择、正则搜索、跨栏全局模糊搜索（类 Telescope）。
- 内置 TOTP 种子实时计算与内置剪贴板库（首版走外部 `bw get totp` 与系统剪贴板命令）。
- 配置文件（首版无配置文件，样式固定一套耐看的 gruvbox 暗色系风格，颜色在 `ui.rs` 中常量定义）。
