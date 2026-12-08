# AiTranslateTools

Windows 托盘常驻的中英划词翻译工具。选中文字，按热键，鼠标旁浮窗流式输出译文。

## 功能

- 中英互译，自动判向，也可在设置里强制方向。
- 全局取词：优先读 UI Automation 选区，读不到才模拟 Ctrl+C 走剪贴板，并恢复原剪贴板内容。
- 可选「松手即译」：鼠标松开就翻译，默认关闭。
- 术语表：一个 CSV 文件双向生效，命中时注入提示词。
- 本地缓存：同一段原文第二次翻译直接出结果，不发请求。
- OpenAI 兼容接口，流式输出。

## 使用

1. 运行 `AiTranslate.App.exe`。首次启动会打开设置页。
2. 填 API 地址（填到 `/v1` 为止）、API Key、模型名，点「测试连接」确认可用。
3. 保存。托盘图标常驻，任务栏不占位置。
4. 在任意程序里选中文字，按 `Ctrl+Alt+T`。

设置页可改热键、开关松手即译、开机自启、清空缓存、打开术语表。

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

## 已知限制

- 只支持 Windows 10 1809 及以上、Windows 11，x64。
- 以管理员权限运行的程序（提权终端、提权编辑器）受 Windows UIPI 限制，读不到选区。程序不申请管理员权限。
- 个别程序（部分 Electron 应用、自绘控件）不暴露 UIA 选区，会走剪贴板兜底。兜底会短暂占用剪贴板，之后恢复原内容。
- 浮窗默认不抢焦点。点一下浮窗后 Esc 关闭、Ctrl+C 复制才可用。
- 单文件发布体积约 157MB。WPF 不支持 Native AOT；单文件压缩会把运行时内存抬高到 130MB 以上，所以关闭了压缩，用磁盘体积换内存。
- 实测常驻内存：私有约 59MB，工作集约 110MB。工作集包含 WPF 与图形栈的共享页，任务管理器显示值会更高。

## 从源码构建

```bash
dotnet build
dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj
dotnet publish src/AiTranslate.App -c Release
```

产物在 `src/AiTranslate.App/bin/Release/net8.0-windows/win-x64/publish/`。

## 技术栈

C# 12 / .NET 8 / WPF，FlaUI.UIA3 读选区，Microsoft.Data.Sqlite 存缓存，DPAPI 加密 API Key。
