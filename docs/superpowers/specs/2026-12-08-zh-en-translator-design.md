# 中英划词翻译工具 设计文档

日期：2026-12-08
状态：待确认

## 1. 意图与原因

做一个只服务于自己使用场景的 Windows 桌面翻译工具。核心诉求三条：

1. 接入大模型翻译，接口用 OpenAI 兼容格式。
2. 划词翻译：在任意程序里选中文字就能翻。
3. 轻量：启动快、内存小、代码量小到一个人能完整读懂。

不基于 pot-app 二次开发。原因是想要完全掌控代码，并加入 pot 没有的两个小创新。同时明确砍掉 pot 里用不到的功能——pot 的大部分体量都在这些功能上。

成功的样子：装了之后平时无感，选中一段英文按一下热键，鼠标旁半秒内开始出中文；常用的句子第二次翻几乎瞬间出结果；整个程序一个进程，任务栏不占位置，只在托盘。

## 2. 范围

只做中文 ↔ 英文互译。不做其他语言对。

### 目标

- 全局划词取词，覆盖浏览器、编辑器、Office、PDF 阅读器等常见程序。
- 两个方向都支持：英译中、中译英。按原文是否含汉字自动判定方向，设置里可强制指定。
- 流式输出，边生成边显示。
- 术语表：用户维护的中英对照词表，命中时注入提示词，保证专有名词译法一致。
- 本地翻译缓存：同一段原文第二次翻译直接命中，不发请求。
- 热键触发为默认；「松手即译」作为可选开关，默认关闭。
- 极简设置页，配置只保留必要项。

### 非目标

- 截图 OCR、语音朗读（TTS）、生词本、插件系统、多引擎并行对照、云同步。
- 跨平台。只支持 Windows。
- 多语言界面。界面只做中文。
- 多语言对。只做中英。

### 反目标（即使功能可用也算失败）

- 常驻内存超过 80MB。
- 冷启动超过 1 秒。
- 需要管理员权限才能运行。
- 日常使用中把用户剪贴板内容弄丢。
- 依赖用户手动安装 .NET 运行时（发布为自包含）。
- 代码量膨胀到无法一个人通读。

## 3. 约束

- Windows 10 1809 及以上、Windows 11，x64。
- 单进程、单实例（命名 Mutex），托盘常驻，不显示任务栏按钮。
- 不允许要求管理员权限。这意味着不能注入其他进程，只能用 UIA 读取和 SendInput 模拟按键。
- 大模型接口必须兼容 OpenAI `/v1/chat/completions`，需要支持 `stream: true`（SSE）。
- 用户自备 API Key。

## 4. 技术选型

**C# 12 / .NET 8 + WPF，自包含单文件发布。**

已比较过的选项与结论：

| 方案 | 体积 | 取词与系统集成 | 结论 |
|---|---|---|---|
| C# + WPF | 约 60MB 自包含 | 最强，UIA、RegisterHotKey、NotifyIcon 全是原生 | 采用 |
| Rust + Tauri | 5–10MB | 强，但 Win32/UIA 需要自己封 COM，样板多 | 放弃，收益不抵成本 |
| Go + Wails | 10MB | 中，Win32 需手写 syscall | 放弃 |
| Python + Qt | 50MB+ | 中，打包臃肿、启动慢 | 放弃 |
| Electron | 100MB+ | 弱 | 放弃 |

关键理由：取词最干净的路径是 UI Automation 读取选区文本，不碰剪贴板。这条路在 .NET 里是 `System.Windows.Automation` 内置能力，其他技术栈要自己封装。单人开发、Windows 专用、要求深度系统集成，四个条件同时指向 C# + WPF。

已知代价，明确接受：

- WPF 不支持 Native AOT。自包含单文件发布体积约 60MB，比 Avalonia 的 25MB 大。用体积换成熟度和稳定性。
- WPF 界面样式需要自己调，不追求花哨。

## 5. 已定的方案（三选一，用户选 C）

**方案 C：热键触发为默认，「松手即译」做开关。**

- 默认：选中文字，按全局热键，浮窗出结果。稳定、不误触发。
- 可选：设置里打开「松手即译」。低层鼠标钩子监听左键抬起，查当前焦点元素的选区，有文本就翻译，默认关闭。
- 两条路径共用同一套取词与翻译代码，只是触发入口不同。

放弃的两条：纯热键（没有无感创新）、纯松手即译（误触发多、钩子易被安全软件关注）。

## 6. 架构

单进程，三层。Core 不依赖 WPF，可单元测试。

```
AiTranslate.sln
├─ src/
│  ├─ AiTranslate.Core/          # 纯逻辑，无 UI 依赖
│  │  ├─ Translation/
│  │  │  ├─ IChatClient.cs       # 流式接口
│  │  │  ├─ OpenAiCompatibleClient.cs  # HttpClient + SSE 解析
│  │  │  ├─ ChatRequest.cs       # 请求模型
│  │  │  └─ StreamingParser.cs   # SSE 行解析
│  │  ├─ Prompting/
│  │  │  ├─ PromptBuilder.cs     # 系统提示词 + 术语注入
│  │  │  └─ LanguageDetector.cs  # 是否含 CJK → 判定方向
│  │  ├─ Glossary/
│  │  │  ├─ GlossaryStore.cs     # 加载/保存 CSV
│  │  │  └─ GlossaryMatcher.cs   # 命中哪些词条
│  │  ├─ Cache/
│  │  │  └─ TranslationCache.cs  # SQLite 读写与淘汰
│  │  └─ Settings/
│  │     └─ AppSettings.cs       # 配置读写 + DPAPI 加密 Key
│  └─ AiTranslate.App/           # WPF 宿主
│     ├─ App.xaml(.cs)           # 单实例、托盘、生命周期
│     ├─ Tray/
│     │  ├─ TrayIcon.cs          # 托盘图标与菜单
│     │  └─ HotkeyManager.cs     # RegisterHotKey + WM_HOTKEY
│     ├─ Selection/
│     │  ├─ ISelectionReader.cs
│     │  ├─ UiaSelectionReader.cs      # 首选
│     │  ├─ ClipboardSelectionReader.cs# 兜底，含剪贴板恢复
│     │  ├─ SelectionCapture.cs        # 编排：UIA 失败则回退
│     │  └─ MouseHook.cs               # WH_MOUSE_LL，松手即译用
│     ├─ Popup/
│     │  ├─ TranslatePopup.xaml(.cs)   # 无边框、不抢焦点、贴鼠标
│     │  └─ PopupPositioner.cs         # 多显示器工作区夹取
│     └─ Settings/
│        └─ SettingsWindow.xaml(.cs)
└─ tests/
   └─ AiTranslate.Core.Tests/    # xUnit
```

依赖方向：App → Core，Core 不反向依赖。第三方便用依赖控制在最少。

## 7. 关键流程

### 7.1 取词

```
触发（热键 或 鼠标抬起）
  → AutomationElement.FocusedElement
  → TryGetCurrentPattern(TextPattern) → GetSelection()
  → 合并选中段，去空白；空则失败
  → 失败则 UIA 第二路径：TextPattern2 / ValuePattern（只读值不算选区，需额外过滤）
  → 仍失败 → 剪贴板兜底
```

剪贴板兜底细节：

1. 记录 `GetClipboardSequenceNumber()`。
2. `SendInput` 发送 Ctrl+C。
3. 轮询序列号变化，最长 150ms，间隔 10ms。
4. 读取文本。
5. 恢复原剪贴板内容：先保留整个 `IDataObject` 再原样回写，覆盖文件、HTML、图片等多格式；回写抛异常时退化为只恢复文本。
6. 恢复失败时不做任何提示，避免打扰。

热键路径下，发送 Ctrl+C 前先等修饰键（Ctrl/Alt/Shift/Win）全部释放，最多等 150ms，避免目标程序把它误判为其他组合键。

「半秒内出字」只对缓存命中和 UIA 路径承诺；剪贴板兜底路径尽力而为，通常 200–400ms。

已知限制：个别程序（部分 Electron 应用、部分自绘控件）UIA 不暴露选区，必须走剪贴板路径，此时可能短暂影响用户剪贴板。以管理员权限运行的程序（提权终端、提权编辑器）受 Windows UIPI 限制，两条路径都读不到，明确不在支持范围。

### 7.2 「松手即译」过滤

默认关闭。打开后，鼠标左键抬起时依次判断：

- 光标不在本程序浮窗内。
- 距上次触发超过 400ms。
- 取到的选中文本长度 2–500 字符。
- 与上一次触发文本不同。
- 文本不是纯空白、纯符号。

任一条不满足即静默退出。

### 7.3 翻译

1. 规范化原文（保留空白结构，不改大小写）。
2. 判定方向：含 CJK 字符 → 译为英文；否则译为中文。设置可强制目标语言。
3. 先截断到 4000 字符，再按**实际发送的文本**计算缓存键：`SHA256(发送文本 + 目标语言 + 模型 + baseUrl + 温度 + 术语表版本 + 提示词版本)`。键基于实际发送内容，所以共享 4000 字符前缀的长文本命中同一结果不会出错。
4. 命中缓存 → 一次性填充结果，标记「缓存」。
5. 未命中 → 流式请求，边收边追加 UI；结束后写入缓存。
6. 异常：401/403 提示「Key 或地址无效」；429 提示「限流」；超时提示「网络超时」。不自动重试。

提示词要求（写入 PromptBuilder，带版本号）：

- 只做中英互译，判断源语言后输出目标语言，不解释、不加前言。
- 保持原文的 Markdown、代码块、占位符、数字与单位不变。
- 命中的术语表条目按指定译法，不许改写。
- 输出只含译文。

### 7.4 浮窗

- 无边框、圆角、半透明背景，`WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`，显示时不抢焦点（重写 `ShowActivated=false` 并处理 `ShowWithoutActivation`）。
- 出现位置：鼠标右下方 12px 偏移；超出所在显示器工作区则翻到左/上侧。用 `MonitorFromPoint` + `GetMonitorInfo`。
- 内容自上而下：原文（默认折叠一行，可展开）、译文流式区、底部操作（复制、重新翻译、锁定）。
- 译文按纯文本显示，等宽字体，Markdown 与代码块保持原样不渲染，不引入渲染库。复制输出原始文本。
- 输入模型：默认不激活，鼠标点击浮窗后才激活。激活后 Esc 关闭、Ctrl+C 复制生效；未激活时按钮和滚动照常响应。
- 不安装全局键盘钩子。Esc 与 Ctrl+C 只在点击激活后可用。
- 关闭触发：未激活时，点击浮窗外、前台窗口变化、8 秒超时，任一满足即关；激活后按失焦关闭。点「锁定」后都不自动关闭，可拖动。

### 7.5 设置与存储

存储目录：`%APPDATA%\AiTranslateTools\`

- `settings.json`：baseUrl、model、targetLang 覆盖、热键、松手即译开关、失焦关闭开关、温度。
- API Key 用 DPAPI（`ProtectedData`，CurrentUser 范围）单独加密存 `secret.bin`，不写进 json。
- `glossary.csv`：`source,target` 两列，UTF-8 BOM，用户可手改。**双向生效**：译英→中时按第 1 列匹配、注入第 2 列；译中→英时按第 2 列匹配、注入第 1 列。一个文件同时服务两个方向，用户不用建两份。
- `cache.db`：SQLite，单表 `cache(key TEXT PRIMARY KEY, source TEXT, target TEXT, created INTEGER)`，上限 20000 行，超出按 `created` 最旧淘汰。

## 8. 两个创新点的最小实现

**交互层：松手即译。** 见 7.2。不做悬停取词、不做 OCR 触发。

**质量层：术语表 + 缓存。** 术语表只在原文命中时注入，避免提示词膨胀；缓存键包含模型、baseUrl、温度、术语表版本和提示词版本，任一变化都不会命中旧译文。均在 Core 内，可单元测试。

## 9. 错误与边界

- 未配置 Key：首次触发时弹出设置页，而不是报错。
- 原文超过 4000 字符：只翻前 4000 字符，浮窗标注「已截断」。
- 无选中文本：热键触发时静默退出，不弹空窗。
- 接口返回非 200：解析 `error.message` 取最短一行显示。
- 多个实例：第二个实例通过命名 Mutex 检测后退出，并唤出已有实例的设置页。
- 显示器拔插、DPI 变化：浮窗位置在每次显示时重新计算，不缓存坐标。

## 10. 测试

单元测试（xUnit，针对 Core）：

- `LanguageDetector`：含汉字、含假名、纯英文、中英混排、纯数字符号。
- `TranslationCache`：命中、未命中、键随模型/术语表版本变化、超限淘汰。
- `GlossaryMatcher`：大小写、边界、无命中时不注入。
- `StreamingParser`：多行 chunk、`[DONE]`、残缺行、空 delta。
- `PromptBuilder`：术语注入格式、超长截断。

手工验收矩阵（每个程序都测热键路径和松手路径）：

记事本、Chrome（普通网页、PDF、输入框）、VS Code、Word、Adobe Reader、Edge、一个 Electron 应用（如 Discord 或 Slack）。

每项检查：能否取到词、浮窗是否抢焦点、剪贴板是否被污染、浮窗位置是否正确。

## 11. 留给实现阶段决定

- 托盘图标与浮窗的具体视觉样式。
- 精确热键默认值（暂定 Ctrl+Alt+T，避开常见冲突）。
- 是否使用 `H.NotifyIcon.Wpf` 还是直接 P/Invoke `Shell_NotifyIcon`。倾向后者，少一个依赖。
- SQLite 是否值得引入 `Microsoft.Data.Sqlite`，还是用内存字典 + 定期落盘 JSON。倾向 SQLite，稳定且查询简单。
- 程序集名与产品名（暂定 AiTranslateTools）。
- 是否需要开机自启（倾向加，默认关）。

## 12. 我替用户做的决定（需确认）

- 界面语言只做中文。
- 缓存上限 20000 行。
- 原文截断阈值 4000 字符。
- 浮窗默认不激活，点击后才接管键盘；不装全局键盘钩子。
- 发布方式为自包含单文件，接受约 60MB 体积。
- 不引入插件系统、不做多引擎对照。
- 剪贴板兜底采用方案 A：保留整个 IDataObject 原样回写，失败才退化为只恢复文本。
