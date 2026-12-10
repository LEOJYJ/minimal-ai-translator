# Minimal AI Translator

[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-lightgrey.svg)](#系统要求)

Windows 托盘常驻的中英划词翻译工具。选中文字按热键，鼠标旁浮窗流式出译文；接任意 OpenAI 兼容接口。

Rust 实现，单文件 11.6MB，空闲工作集约 17MB，冷启动约 46ms。

![翻译浮窗](docs/images/popup.png)

## 特性

- **划词翻译**：优先用 Windows UI Automation 读选区，读不到才模拟 `Ctrl+C` 走剪贴板兜底，并恢复原剪贴板内容。
- **可选「松手即译」**：鼠标拖选后松手即翻译，无需热键；默认关闭。
- **任意大模型**：POST 到 OpenAI 兼容的 `/chat/completions`，流式解析 SSE。DeepSeek、Kimi、Ollama、vLLM 等只要兼容都能用。
- **中英双向**：按选区自动判向，也可在设置里强制方向。
- **术语表**：一个 CSV 文件双向生效，命中后注入提示词，译法固定。
- **本地缓存**：SQLite，同一段原文第二次翻译直接出结果，不发请求。
- **不抢焦点**：浮窗带 `WS_EX_NOACTIVATE`，出结果时你仍能继续在原程序输入。
- **轻量**：单 exe、无需安装运行时、无 Electron。

## 系统要求

Windows 10 1809+ / Windows 11，x64。不需要管理员权限。

## 安装

到 [Releases](../../releases) 下载 `MinimalAITranslator-x.y.z-x64.msi`，双击安装。

- 按用户安装，程序在 `%LOCALAPPDATA%\Programs\MinimalAITranslator`，创建开始菜单和桌面快捷方式。
- 卸载不会删除 `%APPDATA%\MinimalAITranslator` 里的设置、术语表和缓存。

## 快速开始

1. 启动后托盘出现图标，首次运行自动打开设置页。
2. 填**接口地址**（填到 `/v1` 为止，例如 `https://api.deepseek.com/v1`）、**API Key**、**模型名**。
3. 点「测试连接」确认可用，保存。
4. 在任意程序里选中文字，按 `Ctrl+Alt+T`。
5. 译文在鼠标旁出现；点浮窗后 `Esc` 关闭、`Ctrl+C` 复制、`锁定` 后可拖动。

托盘菜单：翻译 / 设置 / 退出。双击托盘图标打开设置。

## 设置项

| 设置 | 说明 |
| --- | --- |
| 接口地址 | OpenAI 兼容根地址，必须写到 `/v1` |
| API Key | DPAPI 加密后存本地，只有当前 Windows 用户能解开 |
| 模型 | 例如 `gpt-4o-mini`、`deepseek-chat` |
| 温度 | 采样温度，默认 `0.2` |
| 热键 | 默认 `Ctrl+Alt+T`，支持 Ctrl/Alt/Shift/Win + 字母、数字、F1–F24 |
| 方向 | 自动判断 / 英译中 / 中译英 |
| 代理 | 留空跟随系统代理，也可手动填写 |
| 停留时间 | 译文完成后浮窗停留秒数，默认 8；`0` 表示不自动关闭 |
| 松手即译 | 拖选松手即翻译，默认关闭 |
| 开机自启 | 写 `HKCU\...\Run` |

![设置页](docs/images/settings.png)

## 术语表

CSV 文件：`%APPDATA%\MinimalAITranslator\glossary.csv`，设置页「打开术语表」可直接编辑。

```csv
source,target
token,词元
prompt,提示词
LLM,大语言模型
```

双向生效、整词匹配、改完即用。完整规则见 [docs/glossary.md](docs/glossary.md)。

## 数据与隐私

所有数据都在本机 `%APPDATA%\MinimalAITranslator`：

| 文件 | 内容 |
| --- | --- |
| `settings.json` | 设置（PascalCase 字段） |
| `secret.bin` | DPAPI 加密的 API Key |
| `glossary.csv` | 术语表 |
| `cache.db` | SQLite 翻译缓存 |

除**选中的文本**（以及命中的术语）发往你自己配置的接口外，程序不向外发送任何数据，不含统计和遥测。

## 已知限制

- 以管理员权限运行的程序受 UIPI 限制：读不到选区，热键也收不到。程序本身不申请提权。
- 部分 Electron 应用和自绘控件不暴露 UIA 选区，走剪贴板兜底。兜底只处理纯文本剪贴板；剪贴板含图片、文件、调色板、图元文件或 HTML 时直接跳过，本次不翻译，剪贴板保持原样。
- 混合 DPI 多显示器未完整验证：跨屏后浮窗位置可能需要再触发一次才准确。
- 只翻译文本，不含 OCR、语音、生词本。

## 性能

2026-12-08，Release 构建，Windows 11 x64，单显示器 2944×1840 @200%。

| 指标 | 实测 |
| --- | --- |
| exe | 11.61MB（预算 15MB） |
| 私有内存 | 3.5MB |
| 工作集 | 17.4MB |
| 冷启动 | 46ms |

## 从源码构建

需要 Rust stable。

```bash
cargo build --release
cargo test
cargo ship        # 构建 + 体积门禁（15MB）
```

- 产物：`target/release/minimal-ai-translator.exe`。
- 默认 MSVC 工具链即可，但 exe 图标需要 `rc.exe`（Visual Studio 生成工具）或 `windres`（MinGW binutils）在 PATH 中；找不到时构建仍成功，只是没有图标。
- 国内网络可给 cargo 配镜像；本项目开发时用 `x86_64-pc-windows-gnu` + MinGW-w64。

打 MSI 安装包（需要 WiX 5）：

```powershell
dotnet tool install --global wix --version 5.0.2
wix extension add -g WixToolset.UI.wixext/5.0.2
powershell -ExecutionPolicy Bypass -File scripts/build-msi.ps1
```

产物在 `dist/`。

## 项目结构

```
src/                Rust 源码
  app.rs            应用状态、触发流程、设置保存
  popup.rs          非激活浮窗、拖动、自动隐藏
  capture/          UIA 取词、剪贴板兜底、热键、鼠标钩子、浮窗定位
  translate/        方向判断、提示词、SSE 解析、HTTP 客户端、翻译管线
  settings*.rs      设置持久化与设置窗口
  cache.rs          SQLite 缓存
  glossary.rs       术语表加载与匹配
  tray.rs           托盘图标与菜单
ui/                 Slint 界面（浮窗、设置页）
assets/             图标与版本资源
installer/          WiX 安装包定义
scripts/            图标生成、构建、体积门禁、MSI 打包
tests/              集成测试
docs/               截图与术语表文档
```

## 测试

74 个集成测试，覆盖方向判断、提示词、术语表、缓存键、SSE 解析、错误映射、过滤规则、浮窗定位、设置读写、DPAPI、UIA/剪贴板辅助逻辑、拖动判定与翻译管线。CI 在 `windows-latest` 上跑测试和体积门禁。

## English

A lightweight Windows tray app for Chinese↔English selection translation. Select text, press the hotkey, and a non-activating popup streams the translation next to the cursor. Works with any OpenAI-compatible endpoint. Rust + Slint, single 11.6MB exe, ~17MB idle working set, ~46ms cold start. UI is Chinese-only for now. Install the MSI from Releases, or build with `cargo build --release`.

## 许可

GPL-3.0。使用 [Slint](https://slint.dev)（GPLv3）构建，因此衍生作品同样需要以 GPLv3 分发。
