# 中英划词翻译工具 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 做一个 Windows 托盘常驻的中英划词翻译工具，接 OpenAI 兼容接口，流式输出，带术语表和本地缓存。

**Architecture:** 单进程，两个项目：`AiTranslate.Core` 放纯逻辑（语言判定、提示词、术语表、缓存、流式解析、编排），不依赖 WPF，全部可单元测试；`AiTranslate.App` 是 WPF 宿主，负责托盘、全局热键、UIA/剪贴板取词、浮窗和设置页。依赖方向只有 App → Core。

**Tech Stack:** C# 12 / .NET 8、WPF、xUnit、Microsoft.Data.Sqlite、FlaUI.UIA3、`System.Windows.Forms.NotifyIcon`、Win32 P/Invoke（RegisterHotKey、SendInput、WH_MOUSE_LL、MonitorFromPoint）。

**Spec:** `docs/superpowers/specs/2026-12-08-zh-en-translator-design.md`

## Global Constraints

- 目标框架：Core `net8.0`，App `net8.0-windows`，x64，Windows 10 1809 及以上。
- 只做中英互译。原文含汉字判为 `ZhToEn`，否则 `EnToZh`；设置可强制指定。
- 输入截断阈值 4000 字符，超出部分不发送，结果标记 `Truncated`。
- 缓存表上限 20000 行，超限按 `created` 最旧淘汰。
- 缓存键 = `SHA256(发送文本 | 目标方向 | 模型 | baseUrl | 温度 | 术语表版本 | 提示词版本)`，字段之间用 `\u001f` 分隔。
- 温度默认 0.2。提示词版本常量 `PromptBuilder.Version = 1`。
- 术语表文件 `%APPDATA%\AiTranslateTools\glossary.csv`，UTF-8 BOM，两列 `source,target`，双向生效。
- 存储目录 `%APPDATA%\AiTranslateTools\`；API Key 用 DPAPI 加密存 `secret.bin`，不进 json。
- 松手即译选区长度 2–500 字符；距上次触发至少 400ms；与上次文本相同不触发。
- 默认热键 `Ctrl+Alt+T`，可配置。
- 不要求管理员权限。提权目标程序不在支持范围，取词失败时静默退出。
- 反目标：常驻内存 >80MB、冷启动 >1s、弄丢剪贴板内容、要求管理员权限、依赖用户自装 .NET 运行时。
- 发布：自包含单文件，接受约 60MB 体积。
- 不引入 Markdown 渲染库；译文纯文本等宽显示。
- 不安装全局键盘钩子；浮窗点击后才激活并接收 Esc / Ctrl+C。
- 单元测试只覆盖 Core。App 层的验收靠手工矩阵，每个 App 任务自带验证步骤。

## Review Focus

- 兜底取词时剪贴板里装着文件或大图：必须原样恢复，不能只剩文本，也不能抛出未捕获异常。（测试在 Task 11）
- UIA 返回空串或上一次的旧选区（浏览器地址栏、PDF 画布）：必须回退剪贴板，不能把空串发去翻译。（测试在 Task 11）
- 中文里夹英文术语，译中→英时必须按术语表第 2 列匹配并注入第 1 列。（测试在 Task 4）
- 流式响应在 JSON 中间断开、单行多个 `data:`、`[DONE]`、空 delta：不能崩溃、不能重复输出。（测试在 Task 5）
- 同一段文本第二次翻译命中缓存；改术语表后再翻必须不命中。（测试在 Task 6）

---

### Task 1: 搭建解决方案骨架

**Files:**
- Create: `AiTranslate.sln`
- Create: `src/AiTranslate.Core/AiTranslate.Core.csproj`
- Create: `src/AiTranslate.App/AiTranslate.App.csproj`
- Create: `tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj`
- Create: `.gitignore`

**Interfaces:**
- Consumes: 无
- Produces: 三个项目与项目引用关系；后续所有任务都在其中加文件。

- [ ] **Step 1: 初始化仓库与项目**

```bash
git init
dotnet new sln -n AiTranslate
dotnet new classlib -n AiTranslate.Core -o src/AiTranslate.Core -f net8.0
dotnet new wpf -n AiTranslate.App -o src/AiTranslate.App -f net8.0
dotnet new xunit -n AiTranslate.Core.Tests -o tests/AiTranslate.Core.Tests -f net8.0
dotnet sln add src/AiTranslate.Core src/AiTranslate.App tests/AiTranslate.Core.Tests
dotnet add tests/AiTranslate.Core.Tests reference src/AiTranslate.Core
dotnet add src/AiTranslate.App reference src/AiTranslate.Core
dotnet add src/AiTranslate.Core package Microsoft.Data.Sqlite
dotnet add src/AiTranslate.App package FlaUI.UIA3
dotnet add src/AiTranslate.App package System.Security.Cryptography.ProtectedData
```

- [ ] **Step 2: 加测试辅助**

新建 `tests/AiTranslate.Core.Tests/TestHelpers.cs`，提供 `IAsyncEnumerable<T>` 的 `ToListAsync` 扩展（`await foreach` 收集到 `List<T>`）。后续任务的所有异步断言都用它，避免额外依赖。

- [ ] **Step 3: 设置 App 项目属性**

`src/AiTranslate.App/AiTranslate.App.csproj` 的 `PropertyGroup` 中加入：

```xml
<TargetFramework>net8.0-windows</TargetFramework>
<UseWPF>true</UseWPF>
<UseWindowsForms>true</UseWindowsForms>
<PlatformTarget>x64</PlatformTarget>
<ApplicationManifest>app.manifest</ApplicationManifest>
```

同一目录新建 `app.manifest`，保留默认模板内容，`requestedExecutionLevel` 设为 `asInvoker`。

- [ ] **Step 4: 写 .gitignore**

内容至少包含 `bin/`、`obj/`、`.vs/`、`*.user`。

- [ ] **Step 5: 验证构建与测试**

Run: `dotnet build` 和 `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj`

Expected: 构建成功，模板自带的 1 个测试通过。

- [ ] **Step 6: 提交**

```bash
git add .
git commit -m "chore: scaffold solution with Core, WPF app and test projects"
```

---

### Task 2: 语言方向判定

**Files:**
- Create: `src/AiTranslate.Core/Language/LanguagePair.cs`
- Create: `src/AiTranslate.Core/Language/LanguageDetector.cs`
- Test: `tests/AiTranslate.Core.Tests/Language/LanguageDetectorTests.cs`

**Interfaces:**
- Consumes: 无
- Produces: `enum LanguagePair { EnToZh, ZhToEn }`，`LanguageDetector.ContainsCjk(string) -> bool`，`LanguageDetector.Detect(string) -> LanguagePair`

- [ ] **Step 1: 写失败的测试**

```csharp
using AiTranslate.Core.Language;
using Xunit;

public class LanguageDetectorTests
{
    [Theory]
    [InlineData("你好世界", LanguagePair.ZhToEn)]
    [InlineData("Hello world", LanguagePair.EnToZh)]
    [InlineData("用 Rust 写一个 CLI", LanguagePair.ZhToEn)]
    [InlineData("こんにちは", LanguagePair.EnToZh)]   // 假名不算汉字，回落英文
    [InlineData("123 !@#", LanguagePair.EnToZh)]
    [InlineData("", LanguagePair.EnToZh)]
    public void Detect_returns_expected_pair(string text, LanguagePair expected)
        => Assert.Equal(expected, LanguageDetector.Detect(text));

    [Fact]
    public void ContainsCjk_true_for_chinese_punctuation_and_hanzi()
        => Assert.True(LanguageDetector.ContainsCjk("，中文。"));

    [Fact]
    public void ContainsCjk_false_for_fullwidth_latin()
        => Assert.False(LanguageDetector.ContainsCjk("ＡＢＣ"));
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter LanguageDetector`

Expected: 编译失败，`LanguageDetector` 不存在。

- [ ] **Step 3: 实现**

`ContainsCjk` 判定区间：U+3000–U+303F（CJK 标点）、U+4E00–U+9FFF、U+3400–U+4DBF、U+FF00–U+FFEF 中的全角标点不算汉字。实现只包含前三个区间的 Hanzi 与 CJK 标点判定，`ＡＢＣ`（U+FF21 区段）必须返回 false。

`LanguagePair` 定义：

```csharp
namespace AiTranslate.Core.Language;
public enum LanguagePair { EnToZh = 0, ZhToEn = 1 }
```

- [ ] **Step 4: 运行测试确认通过**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter LanguageDetector`

Expected: 全部通过。

- [ ] **Step 5: 提交**

```bash
git add src/AiTranslate.Core/Language tests/AiTranslate.Core.Tests/Language
git commit -m "feat: detect zh-en translation direction"
```

---

### Task 3: 提示词与截断

**Files:**
- Create: `src/AiTranslate.Core/Prompting/PromptBuilder.cs`
- Test: `tests/AiTranslate.Core.Tests/Prompting/PromptBuilderTests.cs`

**Interfaces:**
- Consumes: `LanguagePair`
- Produces:
  - `PromptBuilder.Version` = `1`
  - `PromptBuilder.MaxInputChars` = `4000`
  - `PromptBuilder.BuildSystemPrompt(LanguagePair direction, IReadOnlyList<(string Source, string Target)> terms) -> string`
  - `PromptBuilder.Truncate(string text, out bool truncated) -> string`

- [ ] **Step 1: 写失败的测试**

```csharp
[Fact]
public void System_prompt_names_target_language()
{
    var zh = PromptBuilder.BuildSystemPrompt(LanguagePair.EnToZh, []);
    Assert.Contains("中文", zh);
    var en = PromptBuilder.BuildSystemPrompt(LanguagePair.ZhToEn, []);
    Assert.Contains("English", en);
}

[Fact]
public void System_prompt_forbids_explanation_and_keeps_markdown()
{
    var p = PromptBuilder.BuildSystemPrompt(LanguagePair.EnToZh, []);
    Assert.Contains("不要解释", p);
    Assert.Contains("代码块", p);
}

[Fact]
public void Terms_are_injected_as_source_equal_target()
{
    var p = PromptBuilder.BuildSystemPrompt(LanguagePair.EnToZh, [("Transformer", "变换器")]);
    Assert.Contains("Transformer => 变换器", p);
}

[Fact]
public void No_terms_means_no_glossary_section()
    => Assert.DoesNotContain("术语", PromptBuilder.BuildSystemPrompt(LanguagePair.EnToZh, []));

[Fact]
public void Truncate_cuts_at_4000_and_reports()
{
    var text = new string('a', 4500);
    var cut = PromptBuilder.Truncate(text, out var truncated);
    Assert.Equal(4000, cut.Length);
    Assert.True(truncated);
}

[Fact]
public void Truncate_leaves_short_text_untouched()
{
    var cut = PromptBuilder.Truncate("hi", out var truncated);
    Assert.Equal("hi", cut);
    Assert.False(truncated);
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter PromptBuilder`

Expected: 编译失败。

- [ ] **Step 3: 实现 `PromptBuilder`**

系统提示词必须包含这些约束，原文照抄：只在中英之间翻译；不要解释、不要加前言；保留 Markdown、代码块、占位符、数字与单位；输出只含译文。有术语时追加一节，每条形如 `Source => Target`，并写明「必须按此译法，不得改写」。截断用 `text.Length > MaxInputChars ? text[..MaxInputChars] : text`，`truncated` 表示是否发生截断。

- [ ] **Step 4: 运行测试确认通过**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter PromptBuilder`

Expected: 全部通过。

- [ ] **Step 5: 提交**

```bash
git add src/AiTranslate.Core/Prompting tests/AiTranslate.Core.Tests/Prompting
git commit -m "feat: build translation prompt with glossary injection"
```

---

### Task 4: 术语表读取与匹配

**Files:**
- Create: `src/AiTranslate.Core/Glossary/GlossaryEntry.cs`
- Create: `src/AiTranslate.Core/Glossary/GlossaryStore.cs`
- Create: `src/AiTranslate.Core/Glossary/GlossaryMatcher.cs`
- Test: `tests/AiTranslate.Core.Tests/Glossary/GlossaryTests.cs`

**Interfaces:**
- Consumes: `LanguagePair`
- Produces:
  - `record GlossaryEntry(string Source, string Target)`
  - `GlossaryStore.Load(string csvPath) -> GlossaryStore`，`Entries: IReadOnlyList<GlossaryEntry>`，`Version: string`（文件字节 SHA256 前 12 位十六进制）
  - `GlossaryMatcher.Match(string text, IReadOnlyList<GlossaryEntry> entries, LanguagePair direction) -> IReadOnlyList<(string Source, string Target)>`，返回的元组一律是「原文词 => 目标词」，可直接交给 `PromptBuilder`

- [ ] **Step 1: 写失败的测试**

```csharp
private static readonly GlossaryEntry[] Entries =
[
    new("Transformer", "变换器"),
    new("token", "词元"),
];

[Fact]
public void EnToZh_matches_source_column_and_keeps_order()
{
    var hits = GlossaryMatcher.Match("A Transformer uses tokens.", Entries, LanguagePair.EnToZh);
    Assert.Equal([("Transformer", "变换器"), ("token", "词元")], hits);
}

[Fact]
public void ZhToEn_matches_target_column_and_reverses_mapping()
{
    var hits = GlossaryMatcher.Match("这个变换器吃词元", Entries, LanguagePair.ZhToEn);
    Assert.Equal([("变换器", "Transformer"), ("词元", "token")], hits);
}

[Fact]
public void EnToZh_is_case_insensitive_and_word_bounded()
{
    Assert.Empty(GlossaryMatcher.Match("transformers", Entries, LanguagePair.EnToZh));
    Assert.Single(GlossaryMatcher.Match("TOKEN", Entries, LanguagePair.EnToZh));
}

[Fact]
public void No_hit_returns_empty()
    => Assert.Empty(GlossaryMatcher.Match("nothing here", Entries, LanguagePair.EnToZh));

[Fact]
public void Load_reads_bom_csv_and_skips_blank_and_comment_lines()
{
    var path = Path.GetTempFileName();
    File.WriteAllText(path, "\uFEFFsource,target\r\nTransformer,变换器\r\n\r\n#comment,x\r\n", Encoding.UTF8);
    var store = GlossaryStore.Load(path);
    Assert.Single(store.Entries);
    Assert.Equal("变换器", store.Entries[0].Target);
    Assert.Equal(12, store.Version.Length);
}

[Fact]
public void Load_missing_file_returns_empty_store()
{
    var store = GlossaryStore.Load(Path.Combine(Path.GetTempPath(), Guid.NewGuid() + ".csv"));
    Assert.Empty(store.Entries);
    Assert.Equal("empty", store.Version);
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter Glossary`

Expected: 编译失败。

- [ ] **Step 3: 实现**

`GlossaryStore.Load` 用 `File.ReadAllBytes` 算 `Version`；解析时跳过首行表头（若第一行等于 `source,target`）、空行、以 `#` 开头的行；按第一个逗号切分两列并 `Trim`。文件不存在时返回空表、`Version = "empty"`。

`GlossaryMatcher.Match`：`EnToZh` 在 `text` 中按 `Source` 找，英文比较用 `Regex.Escape` + `\b` + `RegexOptions.IgnoreCase`；`ZhToEn` 在 `text` 中按 `Target` 找，纯 `IndexOf`。按文本中出现位置排序，去重。

- [ ] **Step 4: 运行测试确认通过**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter Glossary`

Expected: 全部通过。

- [ ] **Step 5: 提交**

```bash
git add src/AiTranslate.Core/Glossary tests/AiTranslate.Core.Tests/Glossary
git commit -m "feat: load glossary csv and match both directions"
```

---

### Task 5: SSE 解析与 OpenAI 兼容客户端

**Files:**
- Create: `src/AiTranslate.Core/Translation/OpenAiOptions.cs`
- Create: `src/AiTranslate.Core/Translation/IChatClient.cs`
- Create: `src/AiTranslate.Core/Translation/StreamingParser.cs`
- Create: `src/AiTranslate.Core/Translation/OpenAiCompatibleClient.cs`
- Test: `tests/AiTranslate.Core.Tests/Translation/StreamingParserTests.cs`
- Test: `tests/AiTranslate.Core.Tests/Translation/OpenAiCompatibleClientTests.cs`

**Interfaces:**
- Consumes: 无
- Produces:
  - `record OpenAiOptions(string BaseUrl, string ApiKey, string Model, double Temperature = 0.2)`
  - `interface IChatClient { IAsyncEnumerable<string> StreamAsync(string systemPrompt, string userText, CancellationToken ct = default); }`
  - `static IReadOnlyList<string> StreamingParser.ParseSseDataLine(string line)`
  - `OpenAiCompatibleClient(OpenAiOptions options, HttpClient http) : IChatClient`

- [ ] **Step 1: 写失败的测试**

```csharp
[Fact]
public void Parses_content_delta()
{
    var deltas = StreamingParser.ParseSseDataLine(
        "data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}");
    Assert.Equal(["你好"], deltas);
}

[Fact]
public void Ignores_done_blank_and_non_data_lines()
{
    Assert.Empty(StreamingParser.ParseSseDataLine("data: [DONE]"));
    Assert.Empty(StreamingParser.ParseSseDataLine(""));
    Assert.Empty(StreamingParser.ParseSseDataLine(": keep-alive"));
}

[Fact]
public void Ignores_empty_delta_and_truncated_json()
{
    Assert.Empty(StreamingParser.ParseSseDataLine("data: {\"choices\":[{\"delta\":{}}]}"));
    Assert.Empty(StreamingParser.ParseSseDataLine("data: {\"choices\":[{\"delta\""));
}

[Fact]
public void Multiple_data_prefixes_in_one_line_are_all_parsed()
{
    var deltas = StreamingParser.ParseSseDataLine(
        "data: {\"choices\":[{\"delta\":{\"content\":\"A\"}}]} data: {\"choices\":[{\"delta\":{\"content\":\"B\"}}]}");
    Assert.Equal(["A", "B"], deltas);
}
```

客户端测试用自定义 `HttpMessageHandler` 返回分块 SSE 流：

```csharp
[Fact]
public async Task Client_streams_deltas_and_posts_openai_body()
{
    var body = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n" +
               "data: [DONE]\n\n";
    var handler = new StubHandler(body);
    var http = new HttpClient(handler);
    var client = new OpenAiCompatibleClient(
        new OpenAiOptions("https://x.test/v1/", "k", "m1", 0.2), http);

    var text = string.Concat(await client.StreamAsync("sys", "hello").ToListAsync());

    Assert.Equal("Hi", text);
    Assert.Equal("https://x.test/v1/chat/completions", handler.LastRequest!.RequestUri!.ToString());
    Assert.Contains("\"stream\":true", handler.LastBody);
    Assert.Contains("\"model\":\"m1\"", handler.LastBody);
    Assert.Contains("\"temperature\":0.2", handler.LastBody);
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter Streaming`

Expected: 编译失败。

- [ ] **Step 3: 实现**

`ParseSseDataLine`：按 `data:` 切分（一行可能有多个），每段 `Trim`；跳过空、`[DONE]`、`:` 开头；`JsonDocument.Parse` 失败时跳过该段；取 `choices[0].delta.content`，缺失或空串跳过。

`OpenAiCompatibleClient.StreamAsync`：URL 为 `options.BaseUrl.TrimEnd('/') + "/chat/completions"`；`POST`，头 `Authorization: Bearer {key}`、`Content-Type: application/json`；JSON 用 `JsonSerializer` 序列化匿名对象，字段 `model`、`temperature`、`stream = true`、`messages = [{role:"system",content:...},{role:"user",content:...}]`；`HttpCompletionOption.ResponseHeadersRead`；非 2xx 时读响应体，抛 `InvalidOperationException("HTTP {status}: {shortest line of error.message}")`；逐行读流并 `yield return` 每个 delta。

- [ ] **Step 4: 运行测试确认通过**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter Translation`

Expected: 全部通过。

- [ ] **Step 5: 提交**

```bash
git add src/AiTranslate.Core/Translation tests/AiTranslate.Core.Tests/Translation
git commit -m "feat: stream translations from openai-compatible endpoint"
```

---

### Task 6: 翻译缓存

**Files:**
- Create: `src/AiTranslate.Core/Cache/TranslationCache.cs`
- Test: `tests/AiTranslate.Core.Tests/Cache/TranslationCacheTests.cs`

**Interfaces:**
- Consumes: `LanguagePair`、`OpenAiOptions`
- Produces:
  - `TranslationCache(string dbPath, int maxRows = 20000)`，`IDisposable`
  - `static string ComputeKey(string sentText, LanguagePair direction, OpenAiOptions options, string glossaryVersion, int promptVersion)`
  - `bool TryGet(string key, out string translation)`
  - `void Put(string key, string sentText, string translation)`
  - `int Count { get; }`，`void Clear()`

- [ ] **Step 1: 写失败的测试**

```csharp
private static TranslationCache NewCache(out string path)
{
    path = Path.Combine(Path.GetTempPath(), Guid.NewGuid() + ".db");
    return new TranslationCache(path);
}

[Fact]
public void Put_then_TryGet_returns_value()
{
    using var c = NewCache(out _);
    var key = TranslationCache.ComputeKey("hello", LanguagePair.EnToZh, Opt, "g1", 1);
    c.Put(key, "hello", "你好");
    Assert.True(c.TryGet(key, out var t));
    Assert.Equal("你好", t);
}

[Fact]
public void Key_changes_with_model_baseurl_temperature_glossary_and_prompt()
{
    var a = TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt, "g1", 1);
    Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt with { Model = "m2" }, "g1", 1));
    Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt with { BaseUrl = "u2" }, "g1", 1));
    Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt with { Temperature = 0.9 }, "g1", 1));
    Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt, "g2", 1));
    Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt, "g1", 2));
    Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.ZhToEn, Opt, "g1", 1));
}

[Fact]
public void Cache_survives_reopen()
{
    using (var c = NewCache(out var path))
    {
        var key = TranslationCache.ComputeKey("hello", LanguagePair.EnToZh, Opt, "g1", 1);
        c.Put(key, "hello", "你好");
        using var reopened = new TranslationCache(path);
        Assert.True(reopened.TryGet(key, out _));
    }
}

[Fact]
public void Exceeding_max_rows_evicts_oldest()
{
    using var c = new TranslationCache(Path.Combine(Path.GetTempPath(), Guid.NewGuid() + ".db"), maxRows: 2);
    for (var i = 0; i < 3; i++)
        c.Put(TranslationCache.ComputeKey("t" + i, LanguagePair.EnToZh, Opt, "g1", 1), "t" + i, "v" + i);
    Assert.Equal(2, c.Count);
    Assert.False(c.TryGet(TranslationCache.ComputeKey("t0", LanguagePair.EnToZh, Opt, "g1", 1), out _));
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter TranslationCache`

Expected: 编译失败。

- [ ] **Step 3: 实现**

建表 `cache(key TEXT PRIMARY KEY, source TEXT NOT NULL, target TEXT NOT NULL, created INTEGER NOT NULL)`。`put` 用 `INSERT OR REPLACE`，随后若 `COUNT(*) > maxRows`，`DELETE FROM cache WHERE key IN (SELECT key FROM cache ORDER BY created, rowid LIMIT excess)`。`created` 用 `DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()`；同一毫秒内多次写入靠 `rowid` 稳定定序，否则淘汰顺序不确定。

`ComputeKey` 拼接待哈希串：`sentText \u001f direction \u001f model \u001f baseUrl \u001f temperature.ToString("R") \u001f glossaryVersion \u001f promptVersion`，SHA256 后转小写十六进制。

- [ ] **Step 4: 运行测试确认通过**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter TranslationCache`

Expected: 全部通过。

- [ ] **Step 5: 提交**

```bash
git add src/AiTranslate.Core/Cache tests/AiTranslate.Core.Tests/Cache
git commit -m "feat: persistent translation cache keyed by request identity"
```

---

### Task 7: 翻译编排

**Files:**
- Create: `src/AiTranslate.Core/Pipeline/TranslationUpdate.cs`
- Create: `src/AiTranslate.Core/Pipeline/TranslationPipeline.cs`
- Test: `tests/AiTranslate.Core.Tests/Pipeline/TranslationPipelineTests.cs`

**Interfaces:**
- Consumes: `LanguageDetector`、`PromptBuilder`、`GlossaryStore/GlossaryMatcher`、`TranslationCache`、`IChatClient`、`OpenAiOptions`
- Produces:
  - `record TranslationUpdate(string Delta, bool CacheHit, bool Truncated, LanguagePair Direction, bool IsFinal)`
  - `TranslationPipeline(IChatClient chat, TranslationCache cache, Func<IReadOnlyList<GlossaryEntry>> glossary, OpenAiOptions options)`
  - `IAsyncEnumerable<TranslationUpdate> TranslateAsync(string text, LanguagePair? forcedDirection, CancellationToken ct = default)`

行为契约：先发一条 `IsFinal=false, Delta=""` 的元信息更新（带方向与截断标记）；缓存命中时紧跟一条 `Delta=译文, CacheHit=true`，再发 `IsFinal=true`；未命中时逐条发 delta，最后发 `IsFinal=true` 并把完整译文写入缓存。

- [ ] **Step 1: 写失败的测试**

```csharp
private static TranslationPipeline NewPipeline(IChatClient chat, out TranslationCache cache, LanguagePair? _ = null)
{
    cache = new TranslationCache(Path.Combine(Path.GetTempPath(), Guid.NewGuid() + ".db"));
    return new TranslationPipeline(chat, cache, () => [], Opt);
}

[Fact]
public async Task Cache_miss_streams_all_deltas_then_final()
{
    var chat = new FakeChat(["你", "好"]);
    var p = NewPipeline(chat, out var cache);
    var updates = await p.TranslateAsync("hello world", null).ToListAsync();

    Assert.Equal(LanguagePair.EnToZh, updates[0].Direction);
    Assert.Equal("你好", string.Concat(updates.Where(u => !u.IsFinal).Select(u => u.Delta)));
    Assert.True(updates[^1].IsFinal);
    Assert.Equal(1, cache.Count);
}

[Fact]
public async Task Second_call_for_same_text_hits_cache_and_skips_chat()
{
    var chat = new CountingChat("你好");
    var p = NewPipeline(chat, out _);
    await p.TranslateAsync("hello", null).ToListAsync();
    var second = await p.TranslateAsync("hello", null).ToListAsync();

    Assert.Equal(1, chat.Calls);
    Assert.Contains(second, u => u.CacheHit && u.Delta == "你好");
}

[Fact]
public async Task Forced_direction_overrides_detection()
{
    var p = NewPipeline(new FakeChat(["x"]), out _);
    var updates = await p.TranslateAsync("你好", LanguagePair.EnToZh).ToListAsync();
    Assert.Equal(LanguagePair.EnToZh, updates[0].Direction);
}

[Fact]
public async Task Long_text_is_truncated_flagged_and_cached_by_sent_text()
{
    var chat = new CapturingChat();
    var p = NewPipeline(chat, out _);
    var longText = new string('a', 4100);
    var updates = await p.TranslateAsync(longText, null).ToListAsync();

    Assert.True(updates[0].Truncated);
    Assert.Equal(4000, chat.LastUserText!.Length);
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter TranslationPipeline`

Expected: 编译失败。

- [ ] **Step 3: 实现**

顺序固定：`Truncate` → 方向（`forcedDirection ?? Detect(sentText)`，但方向判定用截断后文本）→ `GlossaryMatcher.Match(sentText, glossary(), direction)` → `BuildSystemPrompt` → `ComputeKey(sentText, ...)` → `TryGet` → 命中走缓存快路径，未命中 `await foreach` 流式并累积 → 结束后 `Put`。用户消息就是 `sentText` 本身，不加额外包装。

- [ ] **Step 4: 运行测试确认通过**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter TranslationPipeline`

Expected: 全部通过。

- [ ] **Step 5: 提交**

```bash
git add src/AiTranslate.Core/Pipeline tests/AiTranslate.Core.Tests/Pipeline
git commit -m "feat: orchestrate truncation, glossary, cache and streaming"
```

---

### Task 8: 纯逻辑交互规则

**Files:**
- Create: `src/AiTranslate.Core/Interaction/SelectionFilter.cs`
- Create: `src/AiTranslate.Core/Interaction/PopupPositioner.cs`
- Test: `tests/AiTranslate.Core.Tests/Interaction/SelectionFilterTests.cs`
- Test: `tests/AiTranslate.Core.Tests/Interaction/PopupPositionerTests.cs`

**Interfaces:**
- Consumes: 无
- Produces:
  - `SelectionFilter.ShouldTranslate(string? text, string? lastText, TimeSpan sinceLast, int minLength = 2, int maxLength = 500) -> bool`
  - `record WorkArea(double Left, double Top, double Width, double Height)`
  - `PopupPositioner.Place(double cursorX, double cursorY, double width, double height, WorkArea area) -> (double Left, double Top)`

- [ ] **Step 1: 写失败的测试**

```csharp
[Theory]
[InlineData("hello", true)]
[InlineData("hi", true)]
[InlineData("h", false)]
[InlineData("   ", false)]
[InlineData(null, false)]
[InlineData("!!!", false)]
public void Filter_checks_length_and_content(string? text, bool expected)
    => Assert.Equal(expected, SelectionFilter.ShouldTranslate(text, null, TimeSpan.FromSeconds(5)));

[Fact]
public void Filter_rejects_too_fast_and_duplicate()
{
    Assert.False(SelectionFilter.ShouldTranslate("hello", null, TimeSpan.FromMilliseconds(100)));
    Assert.False(SelectionFilter.ShouldTranslate("hello", "hello", TimeSpan.FromSeconds(5)));
}

[Fact]
public void Filter_rejects_over_500_chars()
    => Assert.False(SelectionFilter.ShouldTranslate(new string('a', 501), null, TimeSpan.FromSeconds(5)));

[Fact]
public void Place_prefers_right_below_and_flips_near_edges()
{
    var area = new WorkArea(0, 0, 1920, 1080);
    Assert.Equal((512, 312), PopupPositioner.Place(500, 300, 400, 200, area));
    Assert.Equal((1316, 300), PopupPositioner.Place(1700, 300, 400, 200, area)); // 右边放不下，翻左
    Assert.Equal((500, 712), PopupPositioner.Place(500, 900, 400, 200, area));   // 下面放不下，翻上
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter Interaction`

Expected: 编译失败。

- [ ] **Step 3: 实现**

`ShouldTranslate`：先判 `text` 非空、`Trim` 后长度在 `[minLength, maxLength]`、至少含一个字母或汉字（`char.IsLetter` 覆盖英文与汉字）；再判 `sinceLast >= 400ms`、`text != lastText`。

`Place`：候选 `(cursorX + 12, cursorY + 12)`；若 `left + width > area.Left + area.Width` 改为 `cursorX - width - 12`；若 `top + height > area.Top + area.Height` 改为 `cursorY - height - 12`；最后把结果夹取到工作区内。

- [ ] **Step 4: 运行测试确认通过**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter Interaction`

Expected: 全部通过。

- [ ] **Step 5: 提交**

```bash
git add src/AiTranslate.Core/Interaction tests/AiTranslate.Core.Tests/Interaction
git commit -m "feat: selection filter and popup placement rules"
```

---

### Task 9: 配置模型与密钥存储

**Files:**
- Create: `src/AiTranslate.Core/Settings/AppSettings.cs`
- Create: `src/AiTranslate.App/Settings/SecretStore.cs`
- Test: `tests/AiTranslate.Core.Tests/Settings/AppSettingsTests.cs`

**Interfaces:**
- Consumes: `LanguagePair`
- Produces:
  - `AppSettings` 属性：`BaseUrl="https://api.openai.com/v1"`、`Model="gpt-4o-mini"`、`Temperature=0.2`、`Hotkey="Ctrl+Alt+T"`、`ReleaseToTranslate=false`、`LaunchAtLogin=false`、`ForcedDirection` (`LanguagePair?`)、`MinSelectionLength=2`、`MaxSelectionLength=500`
  - `AppSettings.Load(string directory) -> AppSettings`
  - `AppSettings.Save(string directory) -> void`
  - `AppSettings.ToOpenAiOptions(string apiKey) -> OpenAiOptions`
  - `SecretStore(string filePath)`，`Load() -> string?`，`Save(string apiKey)`

- [ ] **Step 1: 写失败的测试**

```csharp
[Fact]
public void Defaults_match_spec()
{
    var s = new AppSettings();
    Assert.Equal("https://api.openai.com/v1", s.BaseUrl);
    Assert.Equal("gpt-4o-mini", s.Model);
    Assert.Equal(0.2, s.Temperature);
    Assert.Equal("Ctrl+Alt+T", s.Hotkey);
    Assert.False(s.ReleaseToTranslate);
    Assert.Null(s.ForcedDirection);
}

[Fact]
public void Save_then_load_roundtrips()
{
    var dir = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString());
    var s = new AppSettings { Model = "m2", ReleaseToTranslate = true, ForcedDirection = LanguagePair.ZhToEn };
    s.Save(dir);
    var loaded = AppSettings.Load(dir);
    Assert.Equal("m2", loaded.Model);
    Assert.True(loaded.ReleaseToTranslate);
    Assert.Equal(LanguagePair.ZhToEn, loaded.ForcedDirection);
    Assert.DoesNotContain("k-123", File.ReadAllText(Path.Combine(dir, "settings.json")));
}

[Fact]
public void Missing_settings_file_yields_defaults()
    => Assert.Equal("gpt-4o-mini", AppSettings.Load(Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString())).Model);

[Fact]
public void Corrupt_json_yields_defaults_without_throwing()
{
    var dir = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString());
    Directory.CreateDirectory(dir);
    File.WriteAllText(Path.Combine(dir, "settings.json"), "{ not json");
    Assert.Equal(0.2, AppSettings.Load(dir).Temperature);
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter AppSettings`

Expected: 编译失败。

- [ ] **Step 3: 实现**

`settings.json` 用 `JsonSerializerOptions { WriteIndented = true, Converters = { JsonStringEnumConverter } }`。`Load` 捕获 `JsonException` 与 `IOException` 返回默认值。`SecretStore` 用 `ProtectedData.Protect/Unprotect`（`DataProtectionScope.CurrentUser`），文件不存在返回 null，解密失败返回 null 而不是抛。App 项目需要 `dotnet add src/AiTranslate.App package System.Security.Cryptography.ProtectedData`。

- [ ] **Step 4: 运行测试确认通过**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter AppSettings`

Expected: 全部通过。

- [ ] **Step 5: 提交**

```bash
git add src/AiTranslate.Core/Settings src/AiTranslate.App/Settings tests/AiTranslate.Core.Tests/Settings
git commit -m "feat: settings roundtrip and dpapi-encrypted api key"
```

---

### Task 10: 应用外壳（单实例、托盘、热键、设置页）

**Files:**
- Modify: `src/AiTranslate.App/App.xaml`
- Modify: `src/AiTranslate.App/App.xaml.cs`
- Modify: `src/AiTranslate.App/MainWindow.xaml`（删除，改用纯 WPF 无主窗口）
- Create: `src/AiTranslate.App/Tray/TrayIconHost.cs`
- Create: `src/AiTranslate.App/Tray/HotkeyManager.cs`
- Create: `src/AiTranslate.App/Settings/SettingsWindow.xaml(.cs)`

**Interfaces:**
- Consumes: `AppSettings`、`SecretStore`
- Produces:
  - `TrayIconHost(Icon icon)`，事件 `TranslateRequested`、`SettingsRequested`、`ExitRequested`，`Dispose()`
  - `HotkeyManager(IntPtr hwnd)`，`bool Register(string spec)`，`void Unregister()`，事件 `Pressed`
  - `SettingsWindow(AppSettings settings, string secret)`，`bool Saved`，`AppSettings Settings`

- [ ] **Step 1: 实现单实例与生命周期**

`App.xaml` 去掉 `StartupUri`。`App.OnStartup`：`new Mutex(true, "AiTranslateTools.SingleInstance", out var created)`；未创建则 `Shutdown()`。设置 `ShutdownMode = OnExplicitShutdown`，确保 `MainWindow` 不存在时进程不退出。首次启动若 `secret.bin` 不存在则打开设置页。

- [ ] **Step 2: 实现托盘**

用 `System.Windows.Forms.NotifyIcon`（已启用 `UseWindowsForms`）。图标显示在用 `ToolStripMenuItem`：翻译、设置、退出。双击图标打开设置。

- [ ] **Step 3: 实现热键**

`RegisterHotKey(hwnd, id, modifiers, vk)`，通过 `HwndSource.FromHwnd(hwnd).AddHook` 接收 `WM_HOTKEY = 0x0312`。`hwnd` 来自程序启动时创建的一个不可见 `HwndSource`（宽高 1px、不显示窗口），它同时承载托盘与热键消息。解析规则：`Ctrl`/`Alt`/`Shift`/`Win` 组合 + 单字符或 `F1`–`F12`；解析失败返回 false 并在设置页显示「热键无效」。

- [ ] **Step 4: 实现开机自启**

`LaunchAtLogin` 为真时写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`，值名 `AiTranslateTools`，值为 `Environment.ProcessPath`；为假时删除该值。启动时按设置同步一次（不弹窗、失败静默）。

- [ ] **Step 5: 实现设置页**

字段：BaseUrl、API Key（`PasswordBox`，留空表示不修改）、Model、温度、热键、松手即译、开机自启、强制方向（自动/中译英/英译中）、打开术语表按钮、清空缓存按钮、「测试连接」按钮（发一次 `hello`，显示前 40 字或错误）。保存时写 `settings.json` 与 `secret.bin`，并重新注册热键。

- [ ] **Step 6: 手工验证**

Run: `dotnet run --project src/AiTranslate.App`

Expected: 任务栏无窗口，托盘有图标；重复启动第二个实例立即退出且第一个实例的设置页被唤出；改热键后旧热键失效、新热键唤起设置页。

- [ ] **Step 7: 提交**

```bash
git add src/AiTranslate.App
git commit -m "feat: tray shell with single instance, hotkey and settings window"
```

---

### Task 11: 取词（UIA 优先，剪贴板兜底）

**Files:**
- Create: `src/AiTranslate.Core/Selection/ClipboardPayload.cs`
- Create: `src/AiTranslate.App/Selection/ISelectionReader.cs`
- Create: `src/AiTranslate.App/Selection/UiaSelectionReader.cs`
- Create: `src/AiTranslate.App/Selection/IClipboardBackup.cs`
- Create: `src/AiTranslate.App/Selection/ClipboardBackup.cs`
- Create: `src/AiTranslate.App/Selection/ClipboardSelectionReader.cs`
- Create: `src/AiTranslate.App/Selection/SelectionCapture.cs`
- Test: `tests/AiTranslate.Core.Tests/Selection/ClipboardPayloadTests.cs`

**Interfaces:**
- Consumes: 无
- Produces:
  - `ISelectionReader.ReadSelectedText() -> string?`
  - `SelectionCapture.Capture() -> string?`（先 UIA，空或异常再兜底，全部失败返回 null）
  - `record ClipboardPayload(string? Text, string[]? Files, bool HasImage)`，属性 `HasText`、`HasFiles`、`HasAnyContent`，静态 `Empty`
  - `IClipboardBackup { ClipboardPayload Save(); void Restore(); }`

Core 只保存纯数据，不引用 `System.Windows.DataObject`，保持 `net8.0`。`DataObject` 的读写全部放在 App 的 `ClipboardBackup` 里。

- [ ] **Step 1: 写失败的测试**

```csharp
[Fact]
public void HasText_true_only_for_non_empty_text()
{
    Assert.True(new ClipboardPayload("abc", null, false).HasText);
    Assert.False(new ClipboardPayload(null, null, false).HasText);
    Assert.False(new ClipboardPayload("", null, false).HasText);
}

[Fact]
public void HasFiles_reflects_file_list()
{
    Assert.True(new ClipboardPayload(null, [@"C:\a.txt"], false).HasFiles);
    Assert.False(new ClipboardPayload(null, null, false).HasFiles);
    Assert.False(new ClipboardPayload(null, [], false).HasFiles);
}

[Fact]
public void Any_content_detected()
{
    Assert.False(ClipboardPayload.Empty.HasAnyContent);
    Assert.True(new ClipboardPayload(null, null, true).HasAnyContent);
    Assert.True(new ClipboardPayload("x", null, false).HasAnyContent);
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter ClipboardPayload`

Expected: 编译失败，`ClipboardPayload` 不存在。

- [ ] **Step 3: 实现 `ClipboardPayload` 与 UIA 读取**

用 FlaUI：`new UIA3Automation().FocusedElement`，`element.Patterns.Text.TryGetPattern(out var tp)` 取 `tp.GetSelection()`，拼接每段 `range.GetText(-1)`；`TextPattern2` 再试一次；结果 `Trim()` 后为空则视为失败。任何 COM 异常都吞掉返回 null。读取在 STA 线程执行（`Dispatcher.Invoke`）。

- [ ] **Step 4: 实现剪贴板兜底**

`ClipboardSelectionReader`：先 `ClipboardBackup.Save()`，记录 `GetClipboardSequenceNumber()`，用 `SendInput` 发 `Ctrl+C`（先等修饰键最多 150ms 再发，见 Step 5），每 10ms 轮询序列号，最多 150ms；读到文本后立刻 `Restore()`。无论成败都必须在 `finally` 里恢复。

`ClipboardBackup`：`Save` 取 `Clipboard.GetDataObject()`，同时保留原始对象引用和 `ClipboardPayload`。`Restore` 依次尝试：原对象经 `Clipboard.SetDataObject(original, true)` 回写；失败则用 payload 重建（文本 + `DataFormats.FileDrop`）；再失败只写回文本；仍失败静默，不抛异常。`Save` 返回的 payload 若为 `Empty` 则 `Restore` 直接返回。

- [ ] **Step 5: 实现 UIA 失败回退与修饰键等待**

`SelectionCapture.Capture()`：`UiaSelectionReader.ReadSelectedText()` 非空直接返回；否则 `ClipboardSelectionReader.ReadSelectedText()`。`SendInput` 前轮询 `GetAsyncKeyState` 判断 Ctrl/Alt/Shift/Win 是否仍按下，最多等 150ms 再发。

- [ ] **Step 6: 运行测试并手工验证**

Run: `dotnet test tests/AiTranslate.Core.Tests/AiTranslate.Core.Tests.csproj --filter ClipboardPayload`

Expected: 全部通过。

手工矩阵：记事本、Chrome 普通网页、Chrome 地址栏、VS Code、Word、Adobe Reader、Edge PDF、一个 Electron 应用。每项记录：取词是否成功、剪贴板原内容是否恢复、是否抛异常。

- [ ] **Step 7: 提交**

```bash
git add src/AiTranslate.App/Selection src/AiTranslate.Core/Selection tests/AiTranslate.Core.Tests/Selection
git commit -m "feat: capture selection via uia with clipboard fallback"
```

---

### Task 12: 浮窗与流式显示

**Files:**
- Create: `src/AiTranslate.App/Popup/TranslatePopup.xaml(.cs)`
- Create: `src/AiTranslate.App/Popup/PopupController.cs`
- Modify: `src/AiTranslate.App/App.xaml.cs`

**Interfaces:**
- Consumes: `TranslationPipeline`、`PopupPositioner`、`AppSettings`
- Produces: `PopupController.Show(string sourceText, CancellationToken ct)`，内部订阅 `IAsyncEnumerable<TranslationUpdate>` 更新 UI；`Hide()`

- [ ] **Step 1: 实现窗口与样式**

`WindowStyle=None`、`AllowsTransparency=True`、`ShowInTaskbar=False`、`Topmost=True`、`ShowActivated=False`；`SourceInitialized` 时 `SetWindowLongPtr(hwnd, GWL_EXSTYLE, exstyle | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW)`。圆角半径 8，背景 `#F2181A1D`，前景 `#F0F0F0`，译文用 `Consolas`/`Microsoft YaHei UI` 混合字体。

布局：顶上原文一行（`TextTrimming=CharacterEllipsis`，点击展开）；中间译文 `TextBox`（`IsReadOnly=True`、`AcceptsReturn=True`、自动滚动到底）；底部按钮「复制」「重译」「锁定」。

- [ ] **Step 2: 实现定位与关闭**

显示前用 `MonitorFromPoint` 取光标所在显示器的工作区，调用 `PopupPositioner.Place`。关闭规则：未激活时不随失焦关闭；点击窗口后置 `_activated = true`，此时 `Deactivated` 触发关闭；未激活时用 1s 一次的 `GetForegroundWindow` 轮询检测前台窗口变化来关闭；另有 8s `DispatcherTimer`，流式进行中或已锁定则暂停。不在这里引入全局鼠标钩子，钩子只在 Task 13 为松手即译创建。

- [ ] **Step 3: 实现流式绑定**

`Show` 内 `await foreach`：首条元信息设置方向与「已截断」角标；`CacheHit` 时显示「缓存」角标并一次性填充；普通 delta 追加到 `TextBox` 并 `ScrollToEnd`；`IsFinal` 取消忙碌动画。`CancellationTokenSource` 在 `Hide` 或新一次 `Show` 时取消上一条。

- [ ] **Step 4: 实现复制与锁定**

复制按钮 `Clipboard.SetText(译文)`。锁定后取消超时、允许拖动、窗口可激活（清除 `WS_EX_NOACTIVATE`）。

- [ ] **Step 5: 手工验证**

手工：热键触发后浮窗出现在鼠标旁且不抢焦点；长文流式自动滚动；Esc 在点击浮窗后能关闭；点击外部关闭；锁定后不自动消失且可拖动；多显示器与 150% DPI 下不越界。

- [ ] **Step 6: 提交**

```bash
git add src/AiTranslate.App/Popup src/AiTranslate.App/App.xaml.cs
git commit -m "feat: focus-less popup with streaming results"
```

---

### Task 13: 端到端串联与松手即译

**Files:**
- Create: `src/AiTranslate.App/Selection/MouseHook.cs`
- Create: `src/AiTranslate.App/AppComposition.cs`
- Modify: `src/AiTranslate.App/App.xaml.cs`

**Interfaces:**
- Consumes: 全部前面的组件
- Produces:
  - `MouseHook`：`event EventHandler? LeftButtonUp`，`Start()`/`Dispose()`
  - `AppComposition`：创建 `TranslationPipeline`、`SelectionCapture`、`PopupController`，暴露 `TranslateCommand()`、`Settings` 与 `Reload()`

- [ ] **Step 1: 实现鼠标钩子**

`SetWindowsHookEx(WH_MOUSE_LL)`，`WM_LBUTTONUP` 时触发事件；回调里只做转发，耗时逻辑投递到 UI 线程。程序退出时 `UnhookWindowsHookEx`。

- [ ] **Step 2: 串联热键路径**

热键 → `SelectionCapture.Capture()` → null 则静默 → `SelectionFilter.ShouldTranslate` → `PopupController.Show(text)`。记录 `lastText` 与 `lastAt` 供松手路径复用。

- [ ] **Step 3: 串联松手即译**

仅当 `settings.ReleaseToTranslate` 为真时安装钩子。`LeftButtonUp` → 光标在浮窗内则忽略 → 过滤 → `Capture()` → `Show()`。设置切换时即时启停钩子。

- [ ] **Step 4: 手工验证**

手工：热键路径正常；打开松手即译后，在记事本和 Chrome 里选择文字松手即出结果；拖拽窗口不触发；连续选同一段只触发一次；关闭开关后不再触发。

- [ ] **Step 5: 提交**

```bash
git add src/AiTranslate.App
git commit -m "feat: wire translation flow and optional release-to-translate"
```

---

### Task 14: 打包与验收

**Files:**
- Modify: `src/AiTranslate.App/AiTranslate.App.csproj`
- Create: `README.md`

**Interfaces:**
- Consumes: 全部
- Produces: 可分发单文件 exe；README 写清配置与已知限制

- [ ] **Step 1: 配置单文件发布**

csproj 加：

```xml
<PublishSingleFile>true</PublishSingleFile>
<SelfContained>true</SelfContained>
<RuntimeIdentifier>win-x64</RuntimeIdentifier>
<IncludeNativeLibrariesForSelfExtract>true</IncludeNativeLibrariesForSelfExtract>
<EnableCompressionInSingleFile>true</EnableCompressionInSingleFile>
```

- [ ] **Step 2: 发布并记录体积**

Run: `dotnet publish src/AiTranslate.App -c Release`

Expected: 单个 exe 生成；记录体积，若 >80MB 在 README 注明原因（WPF 无 AOT）。

- [ ] **Step 3: 跑验收矩阵**

在干净环境（无 .NET SDK 的机器或用 `DOTNET_ROOT` 隔离）运行 exe，逐项确认：

- 冷启动到托盘可用 <1s；任务管理器内存 <80MB。
- 热键取词在 Chrome、VS Code、Word、Adobe Reader 可用。
- 术语表加一条后重翻，译法生效；再翻同一段命中缓存且标记「缓存」。
- 剪贴板里先复制一个文件，再在 Electron 应用里兜底取词，确认文件仍在。
- 断网或错误 Key 时浮窗显示可读错误，不崩溃。
- 未配置 Key 首次触发打开设置页。

- [ ] **Step 4: 写 README**

内容：用途、安装、配置（baseUrl 填到 `/v1` 为止）、术语表格式与双向规则、热键、松手即译说明、已知限制（提权程序不支持、个别程序走剪贴板兜底、WPF 体积约 60MB）。

- [ ] **Step 5: 提交**

```bash
git add src/AiTranslate.App/AiTranslate.App.csproj README.md
git commit -m "build: single-file release and acceptance notes"
```
