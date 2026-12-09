# AiTranslateTools

Windows 托盘常驻的中英划词翻译工具。选中文字，按热键，鼠标旁浮窗流式输出译文。Rust 重写版。

## 功能

- 中英互译，自动判向，也可在设置里强制方向。
- 全局取词：优先读 UI Automation 选区，读不到才模拟 Ctrl+C 走剪贴板，并恢复原剪贴板内容。
- 可选「松手即译」：鼠标松开就翻译，默认关闭。
- 术语表：一个 CSV 文件双向生效，命中时注入提示词。
- 本地缓存：同一段原文第二次翻译直接出结果，不发请求。
- OpenAI 兼容接口，流式输出。
- 托盘常驻、单实例、开机自启。

## 使用

1. 运行 `ait.exe`。首次启动会打开设置页。
2. 填 API 地址（填到 `/v1` 为止）、API Key、模型名，点「测试连接」确认可用。
3. 保存。托盘图标常驻，任务栏不占位置。
4. 在任意程序里选中文字，按 `Ctrl+Alt+T`。

设置页可改热键、开关松手即译、开机自启、代理（留空用系统代理）、翻译框停留时间（秒，0 表示不自动关闭）、清空缓存、打开术语表。

托盘菜单：翻译 / 设置 / 退出。双击托盘图标打开设置。

## 数据目录

`%APPDATA%\AiTranslateTools`

- `settings.json`：设置，PascalCase 字段，兼容 v1。
- `secret.bin`：DPAPI（当前用户）加密的 API Key。
- `glossary.csv`：术语表。
- `cache.db`：SQLite 翻译缓存，与 v1 共用同一套键。

## 术语表

路径：`%APPDATA%\AiTranslateTools\glossary.csv`

```csv
source,target
Transformer,变换器
token,词元
```

- UTF-8，两列，第一行是表头。
- 双向生效：英译中时按第 1 列匹配、用第 2 列；中译英时反过来。
- 以 `#` 开头的行会被忽略。
- 改完文件不需要重启，下一次翻译自动读取。

## 安装包

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-msi.ps1
```

产物：`dist/AiTranslate-2.0.3-x64.msi`（约 5.8MB）。

- 按用户安装，不需要管理员权限；程序装到 `%LOCALAPPDATA%\Programs\AiTranslate`，开始菜单创建快捷方式。
- 卸载不删除 `%APPDATA%\AiTranslateTools` 里的设置、术语表和缓存。
- 依赖 WiX 5（v6/v7 需接受付费的 OSMF 协议，不用）：

```powershell
dotnet tool install --global wix --version 5.0.2
wix extension add -g WixToolset.UI.wixext/5.0.2
```

## 图标

`assets/icon.ico` 由 `scripts/make-icon.ps1` 生成：16/20/24/32/40/48/64/128/256 共 9 档，深色圆角方块 + A↔文，小尺寸只保留双箭头。

图标已编入 exe 资源（资源管理器、托盘、设置窗口任务栏共用），MSI 快捷方式也用它。改配色或字形后重新运行：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/make-icon.ps1
cargo build --release
```

## 从源码构建

```bash
cargo build --release
cargo test
cargo ship
```

- 产物：`target/release/ait.exe`。
- `cargo ship` 构建 release 并跑体积门禁（`scripts/check-size.ps1`，预算 15MB）。
- 自动测试 72 个（含热键解析、拖动判定、UIA/剪贴板、流式管线、设置、缓存）。
- 构建需要 `windres`（MinGW binutils）在 PATH 里，用于编译 `assets/app.rc`。

## 实测数据

2026-12-08，Release 构建，Windows 11 x64，单显示器 2944×1840 @200%。

| 指标 | 实测值 |
| --- | --- |
| exe 体积 | 11.61MB（12,172,288 字节），预算 15MB |
| 私有内存（启动后空闲 5s） | 3.50–3.56MB |
| 工作集（启动后空闲 5s） | 17.34–17.40MB |
| 冷启动（3 次取中位） | 46ms（45 / 46 / 476ms） |

冷启动定义为：进程启动到托盘控制窗口创建完成（托盘图标、热键注册就绪）。首次 476ms 是刚构建完的文件缓存冷读；后两次 45–46ms。

## 手动验收清单

在 Windows 11 x64 上实测，证据见 `.superpowers/sdd/2026-12-08-rust-zh-en-translator-plan/task-10-report.md`。

- [x] 图片在剪贴板时选文本触发：UIA 取词成功，浮窗正常翻译；图片仍在剪贴板（64×64 像素校验）。UIA 不可用的控件会走剪贴板兜底；剪贴板含图片、文件或 HTML 格式时直接放弃取词，剪贴板保持原样。
- [x] 旧剪贴板残留：目标控件无选区时不误用旧剪贴板文本，不弹窗，剪贴板内容不变。
- [x] 弹窗出现时在原应用继续输入：3 个字符全部进入原应用，前台窗口不变，浮窗不抢焦点。
- [x] >4000 字符热键翻译：请求实际发送 4000 字符，浮窗显示「已截断」。
- [x] 空白 / 纯空格选区：无反应，剪贴板不变。
- [x] 松手即译：拖动选中触发翻译；同一段文字重复拖动被去重；单击（无拖动）不触发。
- [x] 热键：注册成功后其他进程无法重复注册；设置里改热键并保存后，旧热键释放、新热键生效。
- [x] 托盘：图标存在（`Shell_NotifyIconGetRect` 返回位置）；菜单可显示/关闭；双击回调打开设置；菜单「退出」结束进程。
- [x] 单实例：第二个实例 252ms 内以 0 退出，并唤起已有实例的设置窗口。
- [x] 未配置 API Key：启动打开设置页；热键不弹翻译浮窗、不发请求（托盘气泡无法程序化验证，仅验证了打开设置与不弹窗）。
- [x] 设置保存：写入 settings.json；DPAPI secret 未损坏；重注册热键；HKCU Run 同步（开启写当前 exe 路径，关闭删除）。
- [x] 测试连接：本地 stub 返回成功，状态显示「连接成功」。
- [x] 清空缓存：状态显示「缓存已清空」；随后翻译同一段文字重新发起请求（缓存确已清空）。
- [x] 术语表按钮：创建 `glossary.csv`（含表头）并用 notepad 打开。
- [x] DPI：200% 缩放下浮窗为 880×600 物理像素，位于光标右下方 12px（物理像素）。
- [ ] 多显示器 / 混合 DPI：本机仅 1 个显示器，未验证；浮窗首次定位沿用窗口创建时的 DPI，跨屏可能需要一次 `WM_DPICHANGED` 后才完全准确。
- [ ] 提权目标程序（UIPI）：无法自动验证，见已知限制。

## 已知限制

- 只支持 Windows 10 1809 及以上、Windows 11，x64。
- 以管理员权限运行的程序（提权终端、提权编辑器）受 Windows UIPI 限制，读不到选区，热键也不会被普通权限进程收到。程序不申请管理员权限。
- 个别程序（部分 Electron 应用、自绘控件）不暴露 UIA 选区，会走剪贴板兜底。兜底只处理纯文本剪贴板：先快照，翻译后恢复原内容。若剪贴板含图片（位图 / DIB / DIBV5）、文件、调色板、图元文件或 HTML 格式，兜底会直接跳过，本次不翻译，剪贴板保持原样。
- 浮窗默认不抢焦点。点一下浮窗后 Esc 关闭、Ctrl+C 复制才可用；锁定后的浮窗可用鼠标拖动，拖动同样不抢焦点。
- 流式请求若超过 8 秒没有任何新片段，浮窗会自动隐藏（每次更新都会重置计时）。
- 单实例互斥量是当前用户会话级的；不同用户同时运行互不影响。

## 技术栈

Rust 2021 / Slint 1.19.1（winit + software renderer）/ `windows` 0.62 / rusqlite（bundled SQLite）/ reqwest + rustls。DPAPI 加密 API Key，注册表 `HKCU\...\Run` 控制开机自启。
