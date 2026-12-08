# 轻量翻译工具（Rust 重写）设计文档

日期：2026-12-08
状态：待批准
前身：C# WPF 版本（已合并到 main，tag `v1-wpf`）
Spike 证据：`spike/probe`（git-ignored），结论见文末指标表

## 1. 目标与动机

保留原产品的全部功能，换掉 UI/运行时栈，把体积、内存、启动三项压到真正"轻量"。

用户要求（原话）：1.支持大模型接入翻译。2.支持划词翻译。3.工具尽量轻量化。

WPF 版本已满足功能，但实测 157MB exe、84.7MB 私有内存、2.34s 冷启动。根因是 WPF 无 trimming/AOT，运行时与 WPF/WinForms 全量随包；这不是参数问题，是栈的下限。因此重写为 Rust + Slint，纯原生单 exe，无运行时依赖。

## 2. 目标、非目标、反目标

**目标**
- 中英互译，方向自动检测，支持强制方向。
- 划词翻译：全局热键（默认 Ctrl+Alt+T）+ 可选的"松手即译"。
- 流式输出，首字尽快可见。
- 术语表（CSV，双向生效）与本地缓存（SQLite）。
- 托盘常驻，首次运行引导配置。
- 单文件 exe ≤15MB，工作集 ≤40MB，冷启动 ≤300ms，UIA 抓取 ≤100ms。

**非目标**
- OCR、截图翻译、TTS、生词本、插件系统、多引擎对比、云同步、跨平台、多语言界面。
- 除中英以外的语种对。

**反目标（出现即失败，即使功能可用）**
- exe >15MB，工作集 >40MB，冷启动 >300ms。
- 需要管理员权限；需要用户安装任何运行时。
- 丢失用户剪贴板内容。
- 弹出翻译窗抢焦点或夺走键盘输入。
- 复制兜底把旧剪贴板内容当成本次选中的文本。

## 3. 方案对比（已选 A）

| 方案 | 体积 | 内存 | 启动 | 代价 |
|---|---|---|---|---|
| A. Rust + Slint（选中） | 9.4MB | 5.5MB private / 19MB WS | 126ms | 全量重写；UIA 走 COM 手写 |
| B. Avalonia + 复用 C# Core | 20–30MB | 70–100MB | ~0.5s | 内存仍可能超 80MB，只治体积 |
| C. Rust + Tauri v2 | 6–10MB | 60–100MB | ~400ms | WebView2 多进程，内存无优势 |

选 A：唯一同时满足三项指标。Spike 已验证 UIA 划词、全局热键、剪贴板兜底、SSE 流式、Slint 窗口与中文字体的可行性。

**关键 spike 结论（必须落到实现里）**
- 必须强制软件渲染器：启动时设 `SLINT_BACKEND=winit-software`。femtovg 下内存 95MB、启动 419ms，不可接受；软件渲染下 19MB / 126ms。
- UIA 读选区必须与目标应用同前台；读的是 `GetFocusedElement`。抓取期间不改变前台窗口。
- 剪贴板兜底必须先取 `GetClipboardSequenceNumber`，Ctrl+C 后序列号未变则判定失败，绝不返回旧内容。
- `windows` crate 用 0.62（与 Slint 传递依赖一致），GNU toolchain 可编译。

## 4. 架构

单一 crate（binary），模块按职责分目录：

```
src/
  main.rs            启动、单实例、装配、事件循环
  app.rs             应用状态机（捕获→翻译→弹窗）与线程协作
  settings.rs        settings.json 读写、DPAPI 密钥、路径
  capture/
    uia.rs           IUIAutomation 抓选区（主路径）
    clipboard.rs     Ctrl+C 兜底（备份/恢复全部格式 + 序列号校验）
    mouse_hook.rs    WH_MOUSE_LL，供"松手即译"
    filter.rs        选区过滤（热键与松手两套策略）
    hotkey.rs        RegisterHotKey + 消息窗口
  translate/
    client.rs        reqwest blocking，/chat/completions
    sse.rs           SSE 行解析
    prompt.rs        系统提示词与截断
    detect.rs        中英方向检测
    pipeline.rs      缓存→术语→请求→流式回调
  glossary.rs        CSV 读取、匹配、版本哈希
  cache.rs           rusqlite（bundled），键哈希与淘汰
  popup.rs           Slint 弹窗窗口、NOACTIVATE、定位、自动隐藏
  popup.slint        弹窗 UI
  settings_window.rs 设置窗口装配
  settings.slint     设置 UI
  tray.rs            Shell_NotifyIcon 托盘与菜单
  win.rs             共用 Win32 声明、DPI、前台窗口工具
```

**线程模型**
- 主线程：Slint 事件循环 + 所有 UI 更新（`invoke_from_event_loop`）。
- 捕获线程：`CoInitializeEx(MTA)`，独占 UIA 对象与剪贴板兜底；消息循环处理 WM_HOTKEY 与鼠标钩子。
- 翻译线程：每请求一线程（或小型工作队列），reqwest blocking 流式，delta 通过 channel 送回主线程；新请求取消旧请求（AtomicU64 请求号）。
- 共享状态：`Arc<AppState>`，只读配置用 `arc_swap`/`RwLock`；不用 async runtime。

**弹窗不抢焦点**
取 Slint 窗口的 Win32 HWND（`slint::Window::window_handle()`，启用 `raw-window-handle` 特性），`SetWindowLongPtrW` 加 `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`，`SetWindowPos` 置顶并定位到光标附近。弹窗内需要复制/重试按钮时才允许点击激活（清除 NOACTIVATE）。定位逻辑复用 C# 版规则：光标右下 12px，越界翻转，最后钳制进工作区。

**托盘**：自建 message-only 窗口 + `Shell_NotifyIconW`，右键菜单用 `TrackPopupMenu`；菜单项：翻译、设置、退出；双击打开设置。

**单实例**：命名 mutex `AiTranslateTools.SingleInstance` + 命名事件 `AiTranslateTools.ShowSettings`，第二实例发事件后退出。

## 5. 数据与行为

**路径**：`%APPDATA%\AiTranslateTools\`，含 `settings.json`、`secret.bin`、`glossary.csv`、`cache.db`。

**设置项**（字段与默认值同 C# 版）：BaseUrl=`https://api.openai.com/v1`、Model=`gpt-4o-mini`、Temperature=0.2、Hotkey=`Ctrl+Alt+T`、ReleaseToTranslate=false、LaunchAtLogin=false、ForcedDirection=null、MinSelectionLength=2、MaxSelectionLength=500。JSON 带缩进，枚举写字符串。

**密钥**：DPAPI `CryptProtectData`（CurrentUser，`CRYPTPROTECT_UI_FORBIDDEN`）存 `secret.bin`，与 settings.json 分离。

**术语表**：CSV，首行 `source,target`，支持 `#` 注释与空行，UTF-8 BOM 容忍。版本 = 文件字节 SHA-256 前 12 位十六进制。英译中按源词整词匹配（大小写不敏感，`\b` 语义），中译英按目标词 `IndexOf` 匹配后反向映射；按出现位置排序；术语以 `源 => 译` 追加到系统提示词。

**缓存**：SQLite 表 `cache(key TEXT PRIMARY KEY, source TEXT, target TEXT, created INTEGER)`。键 = SHA-256(`原文␟方向␟模型␟BaseUrl␟温度(round-trip 格式)␟术语表版本␟提示词版本`)。写入后按 `created` 淘汰至上限 2000 条。命中时直接回放全文并标记"缓存"。

**提示词**：中文系统提示，要求只输出译文、不解释、保留 Markdown 结构；输入超过 4000 字符截断并标记"已截断"。

**交互**
- 热键：任意长度文本都翻译（不套 2–500 限制、不去重、无冷却），过长由截断处理；不足 2 字符或有空白则忽略。
- 松手即译（默认关）：鼠标按下到抬起移动 ≥4px 才视为拖选；前台窗口属于本进程时忽略；400ms 冷却；与上次文本相同不重复；长度限制 2–500。
- 弹窗：失焦自动关闭（锁定后不关），Esc 关闭，Ctrl+C 复制译文，重试重新请求（先清空内容）。
- 错误文案：网络超时 → `网络超时`；401/403 → `Key 或地址无效`；429 → `限流`；其余取首行。

## 6. 构建与打包

- `Cargo.toml` release profile：`opt-level="s"`、`lto=true`、`codegen-units=1`、`panic="abort"`、`strip=true`。
- Slint 只启用软件渲染所需特性，不启用 femtovg/GL 后端（若特性无法裁剪，运行时仍强制 software）。
- `rusqlite` 用 `bundled`；TLS 用 `rustls`（避免 OpenSSL 依赖）。
- 产物：单个 `ait.exe`，无安装器，无运行时依赖；自启用写 HKCU `Run`。
- toolchain：`x86_64-pc-windows-gnu`（本机无 MSVC 链接器，且装 VS Build Tools 需管理员）。PATH 需含 `%USERPROFILE%\tools\mingw64\bin`。

## 7. 测试策略

- `cargo test` 覆盖纯逻辑：方向检测、提示词与截断、术语解析/匹配/版本、缓存键与淘汰（真实临时 SQLite）、SSE 解析、选区过滤两套策略、弹窗定位、设置读写（真实临时 JSON）。移植 C# 版 69 个测试的语义。
- Win32/COM 边界（UIA、剪贴板、热键、托盘、DPAPI、HOOK）不做自动单测，用带日志的手动验收清单：记事本、Chrome 页面/地址栏/PDF、VS Code、Word、Edge、Electron 应用；图片/文件剪贴板保留；焦点不被抢；多显示器与 125%/150% DPI；冷启动与内存。
- 每次发布前跑发布体积检查脚本，超过 15MB 即失败。

## 8. 风险与未决

- Slint 取 HWND 设置 NOACTIVATE 依赖 `raw-window-handle` 特性；若 API 不可用，退回"不激活 + 300ms 后检查前台"的折中，Task 1 必须先验证。
- 软件渲染下的中文字形观感仅做了编译级验证，首个 UI 任务需肉眼确认（嵌入/指定系统雅黑）。
- Slint GPLv3：个人自用已确认接受。
- Win11 记事本等打包应用的 UIA 行为与 Win32 应用略有差异，验收清单需覆盖。
- C# 源码从工作树移除，通过 tag `v1-wpf` 保留；如需对照可 `git show v1-wpf:path`。

## 9. 需求澄清（builder check 后确定）

**弹窗交互（沿用 v1 契约）**：弹窗始终以 `WS_EX_NOACTIVATE` 打开，显示时不吃键盘；点击弹窗内部才清除该标志并激活，激活后 Esc 关闭、Ctrl+C 复制、拖动（锁定时）可用。未激活时：前台窗口变化即关闭，8 秒后自动关闭。锁定后不自动关闭。不引入全局键盘钩子。

**与 v1 数据共存**：直接复用 `%APPDATA%\AiTranslateTools` 下四个文件，不迁移、不改名。读取 v1 的 `settings.json`（PascalCase 字段名、枚举字符串）、DPAPI 无 entropy 的 `secret.bin`、`glossary.csv`、`cache.db`（表结构与键算法保持可复用，旧记录继续命中；超上限按 `created` 淘汰）。单实例 mutex / 事件名沿用 v1：升级前需先退出 v1 进程。

**剪贴板失败策略**：备份阶段任一格式复制失败 → 放弃兜底，不发送 Ctrl+C，剪贴板保持原样。发送后序列号未变 → 判定失败并恢复。恢复前若序列号又被外部程序改变 → 跳过恢复，绝不覆盖更新的内容。

**网络**：默认读取系统代理（注册表 `ProxyEnable` / `ProxyServer`，`AutoConfigURL` 存在时按直连处理），TLS 使用系统根证书（`rustls-native-certs`）。设置界面提供可选手动代理字段，留空即用系统设置。

**首次运行**：无密钥时启动即打开设置窗口。未配置时按热键 → 打开设置并在托盘气泡提示“先配置 API Key”，不弹翻译窗。

## 10. 交付顺序（供计划拆分）

1. crate 骨架 + 构建配置 + 发布体积检查。
2. 纯逻辑模块（detect/prompt/glossary/cache/sse/filter/position）+ 单测。
3. 设置与 DPAPI。
4. UIA + 剪贴板兜底（含序列号校验）。
5. 翻译流水线 + 流式回调。
6. 弹窗（Slint，NOACTIVATE、定位、错误与重试）。
7. 热键、托盘、单实例、自启、松手即译。
8. 端到端验收与体积/内存/启动复测。
