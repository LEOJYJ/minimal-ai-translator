# Rust 轻量翻译工具 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 用 Rust + Slint 重写中英划词翻译工具，单文件 exe ≤15MB、内存 ≤40MB、冷启动 ≤300ms，功能与 v1（C#/WPF，tag `v1-wpf`）对齐。

**Architecture:** 单一 crate，lib + 薄 bin。纯逻辑模块（检测、提示词、术语、缓存、SSE、过滤、定位、设置）全部 `cargo test` 覆盖；Win32/COM 边界（UIA、剪贴板、热键、钩子、托盘、DPAPI）封装在独立模块，用手动验收清单验证。主线程跑 Slint 事件循环，捕获线程做 COM/UIA 与消息循环，翻译线程做阻塞流式请求。

**Tech Stack:** Rust 2021, slint 1.8（强制软件渲染）, windows 0.62, reqwest 0.12（blocking + rustls-native-certs）, rusqlite 0.32（bundled）, serde/serde_json, sha2, winreg.

**Spec:** `docs/superpowers/specs/2026-12-08-rust-zh-en-translator-design.md`

## Global Constraints

- 体积预算：`target/release/ait.exe` ≤15MB；工作集 ≤40MB；冷启动 ≤300ms；UIA 抓取 ≤100ms。
- 产物为单个 exe，无安装器、无运行时依赖、不需要管理员权限。
- 启动时必须强制软件渲染器：`SLINT_BACKEND=winit-software`（在创建任何窗口之前设置）。
- 数据目录 `%APPDATA%\AiTranslateTools\`，文件名 `settings.json` / `secret.bin` / `glossary.csv` / `cache.db`，与 v1 完全一致，不做迁移、不改共享名。
- 单实例名 `AiTranslateTools.SingleInstance`，唤起设置事件名 `AiTranslateTools.ShowSettings`，自启注册表值 HKCU\Software\Microsoft\Windows\CurrentVersion\Run 下的 `AiTranslateTools`。
- 设置 JSON 字段用 PascalCase（`BaseUrl`、`Model`、`Temperature`、`Hotkey`、`ReleaseToTranslate`、`LaunchAtLogin`、`ForcedDirection`、`MinSelectionLength`、`MaxSelectionLength`），v1 文件可直接读；新增 `Proxy` 字段，缺省为空。
- 默认值：BaseUrl `https://api.openai.com/v1`，Model `gpt-4o-mini`，Temperature 0.2，Hotkey `Ctrl+Alt+T`，MinSelectionLength 2，MaxSelectionLength 500。
- 提示词版本 `1`，输入上限 4000 字符。
- 缓存键必须与 v1 字节一致：SHA-256(小写 hex)，字段顺序 `原文`、`方向`、`模型`、`BaseUrl`、`温度`、`术语表版本`、`提示词版本`，用 `\u{1f}` 连接；方向写 `EnToZh`/`ZhToEn`；温度用最短往返格式（Rust `f64::to_string`）。
- 术语表版本 = 文件字节 SHA-256 前 12 位小写 hex；空表版本为 `empty`。
- 错误文案固定：超时 `网络超时`；401/403 `Key 或地址无效`；429 `限流`；其余取响应首行。
- 构建环境：`x86_64-pc-windows-gnu`，PATH 需含 `%USERPROFILE%\tools\mingw64\bin` 与 `%USERPROFILE%\.cargo\bin`；cargo 镜像已在 `%USERPROFILE%\.cargo\config.toml`。
- 提交信息用 conventional commits（`feat:` / `test:` / `build:` / `fix:`）。

## Review Focus

1. 剪贴板里有图片/文件/HTML 时触发兜底：必须放弃兜底且不改动剪贴板，绝不能清空用户内容。（Task 8）
2. 上次复制的旧文本残留在剪贴板：Ctrl+C 后序列号未变时必须判定失败，不能把旧文本当选中内容。（Task 8）
3. 弹窗出现不得抢走正在输入的应用焦点：窗口必须带 `WS_EX_NOACTIVATE`，输入继续落在原应用。（Task 9 手动验收）
4. 超长选区：热键路径必须照常翻译并标记"已截断"，不能因为 2–500 上限静默丢弃。（Task 2 截断 + Task 6 热键过滤）
5. 空白、纯符号、全角字符、中英混排：方向判断与过滤必须给出确定结果，空白不翻译。（Task 2）

---

### Task 1: Crate 骨架、构建配置与体积闸门

**Files:**
- Create: `Cargo.toml`, `build.rs`, `src/lib.rs`, `src/main.rs`, `ui/main.slint`, `scripts/check-size.ps1`, `tests/smoke.rs`
- Modify: `.gitignore`（加 `target/`）

**Interfaces:**
- Consumes: 无
- Produces: crate `ait`（lib + bin），`pub const APP_NAME: &str = "AiTranslateTools";`，`pub const SIZE_BUDGET_MB: u64 = 15;`，`pub fn startup_log_ms(start: std::time::Instant)`；后续所有模块挂到 `src/lib.rs` 的 `pub mod` 下。

- [ ] **Step 1: 写失败测试**

```rust
// tests/smoke.rs
#[test]
fn crate_identity_is_stable() {
    assert_eq!(ait::APP_NAME, "AiTranslateTools");
    assert_eq!(ait::SIZE_BUDGET_MB, 15);
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test --test smoke`
Expected: FAIL — `no library targets found` 或 `unresolved import ait`

- [ ] **Step 3: 建立骨架**

`Cargo.toml`：package `ait`，version `2.0.0`，edition 2021；`[lib] name="ait"`；依赖 `slint="1.8"`、`windows="0.62"`（按编译错误逐项加 `Win32_*` 特性）、`reqwest={version="0.12",default-features=false,features=["blocking","json","rustls-tls-native-roots"]}`、`serde={version="1",features=["derive"]}`、`serde_json="1"`、`rusqlite={version="0.32",features=["bundled"]}`、`sha2="0.10"`、`winreg="0.52"`；`[build-dependencies] slint-build="1.8"`；release profile `opt-level="s"`、`lto=true`、`codegen-units=1`、`panic="abort"`、`strip=true`。

`build.rs`：`slint_build::compile("ui/main.slint").unwrap();`

`src/lib.rs`：`pub const APP_NAME: &str = "AiTranslateTools";`、`pub const SIZE_BUDGET_MB: u64 = 15;`、`pub fn startup_log_ms(start: std::time::Instant)` 打印 `startup_ms=N` 到 stderr。

`src/main.rs`：最先 `std::env::set_var("SLINT_BACKEND", "winit-software");`，记录 `Instant::now()`，创建 `ui/main.slint` 的窗口并 `run()`。

`ui/main.slint`：480x260 深色窗口，标题 `AiTranslate`，一行中文 `中文渲染检查：你好，世界`。

`scripts/check-size.ps1`：读取 `target/release/ait.exe` 字节数，打印 MB，超过 15 时 `exit 1`。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test --test smoke`
Expected: PASS（1 passed）

Run: `cargo build --release; ./scripts/check-size.ps1`
Expected: 打印 `OK <n>MB`，exit 0

- [ ] **Step 5: 手动确认渲染与预算**

启动 `target/release/ait.exe`，确认：中文无方框、窗口不闪白、任务管理器私有内存 <40MB、stderr 的 `startup_ms` <300。

- [ ] **Step 6: 提交**

```bash
git add Cargo.toml Cargo.lock build.rs src/lib.rs src/main.rs ui/main.slint scripts/check-size.ps1 tests/smoke.rs .gitignore
git commit -m "feat: rust crate skeleton with software-rendered slint shell"
```

---

### Task 2: 方向检测、提示词与截断

**Files:**
- Create: `src/translate/mod.rs`, `src/translate/detect.rs`, `src/translate/prompt.rs`, `tests/detect.rs`, `tests/prompt.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: 无
- Produces:
  - `pub enum Direction { EnToZh, ZhToEn }`（`Copy, Clone, PartialEq, Eq, Debug`，serde 序列化为 `"EnToZh"`/`"ZhToEn"`）
  - `pub fn contains_cjk(s: &str) -> bool`
  - `pub fn detect(s: &str) -> Direction`
  - `pub const PROMPT_VERSION: u32 = 1;`
  - `pub const MAX_INPUT_CHARS: usize = 4000;`
  - `pub fn build_system_prompt(direction: Direction, terms: &[(String, String)]) -> String`
  - `pub fn truncate(text: &str) -> (String, bool)`

- [ ] **Step 1: 写失败测试**

```rust
// tests/detect.rs
use ait::translate::detect::{contains_cjk, detect, Direction};
#[test] fn plain_english_is_en_to_zh() { assert_eq!(detect("hello world"), Direction::EnToZh); }
#[test] fn chinese_is_zh_to_en() { assert_eq!(detect("你好，世界"), Direction::ZhToEn); }
#[test] fn mixed_prefers_zh_to_en() { assert_eq!(detect("hello 世界"), Direction::ZhToEn); }
#[test] fn fullwidth_latin_is_not_cjk() { assert!(!contains_cjk("ＡＢＣ１２３")); }
#[test] fn ideographic_space_counts_as_cjk() { assert!(contains_cjk("　")); }
#[test] fn empty_is_en_to_zh() { assert_eq!(detect(""), Direction::EnToZh); }
```

```rust
// tests/prompt.rs
use ait::translate::detect::Direction;
use ait::translate::prompt::{build_system_prompt, truncate, MAX_INPUT_CHARS, PROMPT_VERSION};
#[test] fn version_is_one() { assert_eq!(PROMPT_VERSION, 1); }
#[test] fn prompt_forbids_explanation_and_keeps_markdown() {
    let p = build_system_prompt(Direction::EnToZh, &[]);
    assert!(p.contains("不要解释")); assert!(p.contains("代码块")); assert!(p.contains("Markdown"));
}
#[test] fn prompt_includes_terms_in_order() {
    let p = build_system_prompt(Direction::EnToZh, &[("token".into(), "令牌".into()), ("prompt".into(), "提示词".into())]);
    let i = p.find("token => 令牌").unwrap(); let j = p.find("prompt => 提示词").unwrap();
    assert!(i < j);
}
#[test] fn prompt_has_no_glossary_section_when_empty() {
    assert!(!build_system_prompt(Direction::ZhToEn, &[]).contains("=>"));
}
#[test] fn truncate_keeps_short_text() { assert_eq!(truncate("abc"), ("abc".to_string(), false)); }
#[test] fn truncate_counts_chars_not_bytes() {
    let long = "中".repeat(MAX_INPUT_CHARS + 1);
    let (t, cut) = truncate(&long);
    assert!(cut); assert_eq!(t.chars().count(), MAX_INPUT_CHARS);
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test --test detect --test prompt`
Expected: FAIL — `unresolved import ait::translate`

- [ ] **Step 3: 实现**

`contains_cjk` 统计 `U+4E00..=U+9FFF`、`U+3400..=U+4DBF`、`U+3000..=U+303F`。`detect` 有 CJK 即 `ZhToEn`，否则 `EnToZh`。

`build_system_prompt`：中文系统提示，包含"只输出译文""不要解释""保留原文 Markdown 结构与代码块"；`terms` 非空时追加段落标题"术语表（必须遵守）"，每行 `源 => 译`，顺序与入参一致。`truncate` 按 `char` 计数，超过 4000 截断并返回 `true`。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test --test detect --test prompt`
Expected: PASS（12 passed）

- [ ] **Step 5: 提交**

```bash
git add src/lib.rs src/translate tests/detect.rs tests/prompt.rs
git commit -m "feat: direction detection, prompt builder and truncation"
```

---

### Task 3: 术语表解析、版本与匹配

**Files:**
- Create: `src/glossary.rs`, `tests/glossary.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `Direction`, `detect`
- Produces:
  - `pub struct GlossaryEntry { pub source: String, pub target: String }`
  - `pub struct GlossaryStore { pub entries: Vec<GlossaryEntry>, pub version: String }`，`GlossaryStore::empty()`（version `"empty"`），`GlossaryStore::load(path: &Path) -> GlossaryStore`（任何 IO/解析错误 → `empty()`）
  - `pub fn sha12(bytes: &[u8]) -> String`
  - `pub fn match_terms(text: &str, entries: &[GlossaryEntry], direction: Direction) -> Vec<(String, String)>`

- [ ] **Step 1: 写失败测试**

```rust
// tests/glossary.rs
use ait::glossary::{match_terms, sha12, GlossaryEntry, GlossaryStore};
use ait::translate::detect::Direction;
fn store(csv: &str) -> GlossaryStore {
    let dir = std::env::temp_dir().join(format!("ait-gloss-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("g{}.csv", csv.len()));
    std::fs::write(&p, csv).unwrap();
    GlossaryStore::load(&p)
}
#[test] fn parses_header_comments_and_blanks() {
    let s = store("\u{feff}source,target\n# c\n\ntoken,令牌\nprompt,提示词\n");
    assert_eq!(s.entries.len(), 2); assert_eq!(s.entries[0].source, "token");
}
#[test] fn version_is_twelve_lower_hex_and_content_sensitive() {
    let a = store("source,target\ntoken,令牌\n"); let b = store("source,target\ntoken,符\n");
    assert_eq!(a.version.len(), 12); assert!(a.version.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    assert_ne!(a.version, b.version);
}
#[test] fn empty_store_has_empty_version() { assert_eq!(GlossaryStore::empty().version, "empty"); }
#[test] fn en_to_zh_matches_case_insensitively() {
    let e = vec![GlossaryEntry { source: "token".into(), target: "令牌".into() }];
    assert_eq!(match_terms("A Token here", &e, Direction::EnToZh), vec![("token".into(), "令牌".into())]);
}
#[test] fn en_to_zh_respects_word_boundaries() {
    let e = vec![GlossaryEntry { source: "token".into(), target: "令牌".into() }];
    assert!(match_terms("transformers", &e, Direction::EnToZh).is_empty());
    assert_eq!(match_terms("token.", &e, Direction::EnToZh).len(), 1);
}
#[test] fn zh_to_en_reverses_mapping_and_orders_by_position() {
    let e = vec![
        GlossaryEntry { source: "prompt".into(), target: "提示词".into() },
        GlossaryEntry { source: "token".into(), target: "令牌".into() },
    ];
    assert_eq!(match_terms("令牌和提示词", &e, Direction::ZhToEn),
        vec![("令牌".into(), "token".into()), ("提示词".into(), "prompt".into())]);
}
#[test] fn sha12_is_stable() { assert_eq!(sha12(b"abc"), sha12(b"abc")); assert_eq!(sha12(b"abc").len(), 12); }
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test --test glossary`
Expected: FAIL — `unresolved import ait::glossary`

- [ ] **Step 3: 实现**

读文件字节算 `sha12`，再按 UTF-8 解析：跳过 BOM、首行表头、空行、`#` 开头；按首个逗号拆两列并 trim。`match_terms`：英译中逐词比较（小写），要求两侧非字母数字（等价 `\b`）；中译英在原文中找 `target` 的所有出现位置，反向映射为 `(target, source)`；结果按位置升序。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test --test glossary`
Expected: PASS（7 passed）

- [ ] **Step 5: 提交**

```bash
git add src/lib.rs src/glossary.rs tests/glossary.rs
git commit -m "feat: glossary csv load, version hash and term matching"
```

---

### Task 4: 翻译缓存（SQLite）

**Files:**
- Create: `src/cache.rs`, `tests/cache.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `Direction`
- Produces:
  - `pub const MAX_ENTRIES: i64 = 2000;`
  - `pub struct TranslationCache`，`open(path: &Path) -> rusqlite::Result<Self>`（建表 `cache(key TEXT PRIMARY KEY, source TEXT, target TEXT, created INTEGER)`）
  - `pub fn compute_key(sent: &str, direction: Direction, model: &str, base_url: &str, temperature: f64, glossary_version: &str, prompt_version: u32) -> String`
  - `get(&self, key: &str) -> Option<String>`、`put(&self, key: &str, source: &str, target: &str) -> rusqlite::Result<()>`、`count(&self) -> i64`、`clear(&self) -> rusqlite::Result<()>`

- [ ] **Step 1: 写失败测试**

```rust
// tests/cache.rs
use ait::cache::{compute_key, TranslationCache, MAX_ENTRIES};
use ait::translate::detect::Direction;
fn tmp() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("ait-cache-{}-{}.db", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()))
}
fn key(sent: &str) -> String { compute_key(sent, Direction::EnToZh, "m", "u", 0.2, "empty", 1) }
#[test] fn key_is_64_lower_hex() {
    let k = key("hello"); assert_eq!(k.len(), 64);
    assert!(k.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
}
#[test] fn key_changes_with_every_input() {
    let base = key("hello");
    assert_ne!(base, compute_key("hello!", Direction::EnToZh, "m", "u", 0.2, "empty", 1));
    assert_ne!(base, compute_key("hello", Direction::ZhToEn, "m", "u", 0.2, "empty", 1));
    assert_ne!(base, compute_key("hello", Direction::EnToZh, "m2", "u", 0.2, "empty", 1));
    assert_ne!(base, compute_key("hello", Direction::EnToZh, "m", "u2", 0.2, "empty", 1));
    assert_ne!(base, compute_key("hello", Direction::EnToZh, "m", "u", 0.3, "empty", 1));
    assert_ne!(base, compute_key("hello", Direction::EnToZh, "m", "u", 0.2, "abc123abc123", 1));
    assert_ne!(base, compute_key("hello", Direction::EnToZh, "m", "u", 0.2, "empty", 2));
}
#[test] fn put_get_roundtrip_and_persist() {
    let p = tmp();
    { let c = TranslationCache::open(&p).unwrap(); c.put(&key("hello"), "hello", "你好").unwrap(); }
    let c = TranslationCache::open(&p).unwrap();
    assert_eq!(c.get(&key("hello")).as_deref(), Some("你好"));
}
#[test] fn evicts_oldest_beyond_limit() {
    let c = TranslationCache::open(&tmp()).unwrap();
    for i in 0..(MAX_ENTRIES + 5) { c.put(&format!("k{i}"), "s", "t").unwrap(); }
    assert_eq!(c.count(), MAX_ENTRIES); assert!(c.get("k0").is_none()); assert!(c.get("k2004").is_some());
}
#[test] fn clear_empties_table() {
    let c = TranslationCache::open(&tmp()).unwrap();
    c.put("k", "s", "t").unwrap(); c.clear().unwrap(); assert_eq!(c.count(), 0);
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test --test cache`
Expected: FAIL — `unresolved import ait::cache`

- [ ] **Step 3: 实现**

`compute_key` 用 `sha2::Sha256`，按 Global Constraints 的顺序与分隔符拼接（方向字符串 `EnToZh`/`ZhToEn`，温度 `temperature.to_string()`），输出小写 hex。`put` 用 `INSERT OR REPLACE`，`created` 取 `SystemTime::now()` 秒；随后执行与 v1 相同的淘汰 SQL：`DELETE FROM cache WHERE key IN (SELECT key FROM cache ORDER BY created, rowid LIMIT $excess)`。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test --test cache`
Expected: PASS（5 passed）

- [ ] **Step 5: 提交**

```bash
git add src/lib.rs src/cache.rs tests/cache.rs
git commit -m "feat: sqlite translation cache with v1-compatible keys"
```

---

### Task 5: SSE 解析、HTTP 客户端与错误映射

**Files:**
- Create: `src/translate/sse.rs`, `src/translate/client.rs`, `tests/sse.rs`, `tests/client.rs`
- Modify: `src/translate/mod.rs`

**Interfaces:**
- Consumes: `build_system_prompt` 的输出（仅作为字符串传入）
- Produces:
  - `pub fn parse_sse_line(line: &str) -> Option<String>`（忽略空行、`[DONE]`、`:` 开头、坏 JSON、空 delta）
  - `pub struct ClientConfig { pub base_url: String, pub api_key: String, pub model: String, pub temperature: f64, pub proxy: Option<String> }`
  - `pub enum TranslateError { Timeout, Unauthorized, RateLimited, Http(u16, String), Network(String) }`，`pub fn user_message(&self) -> &'static str` 或 `String`
  - `pub fn stream_chat(cfg: &ClientConfig, system: &str, user: &str, cancel: &std::sync::atomic::AtomicU64, my_id: u64, on_delta: &mut dyn FnMut(&str)) -> Result<(), TranslateError>`
  - `pub fn pick_proxy(registry_value: &str) -> Option<String>`（`host:port` 或 `http=..;https=..`，https 优先）
  - `pub fn system_proxy() -> Option<String>`（读 HKCU `ProxyEnable`/`ProxyServer`；`ProxyEnable` 非 1 或有 `AutoConfigURL` 时返回 None，否则 `pick_proxy`）

- [ ] **Step 1: 写失败测试**

```rust
// tests/sse.rs
use ait::translate::sse::parse_sse_line;
#[test] fn extracts_content_delta() {
    assert_eq!(parse_sse_line(r#"data: {"choices":[{"delta":{"content":"你"}}]}"#).as_deref(), Some("你"));
}
#[test] fn ignores_done_blank_and_comments() {
    assert!(parse_sse_line("data: [DONE]").is_none());
    assert!(parse_sse_line("").is_none());
    assert!(parse_sse_line(": keep-alive").is_none());
}
#[test] fn ignores_empty_and_malformed_payloads() {
    assert!(parse_sse_line(r#"data: {"choices":[{"delta":{}}]}"#).is_none());
    assert!(parse_sse_line(r#"data: {"choices":[{"delta":{"cont"#).is_none());
}
#[test] fn handles_double_data_prefix() {
    assert_eq!(parse_sse_line(r#"data: data: {"choices":[{"delta":{"content":"x"}}]}"#).as_deref(), Some("x"));
}
```

```rust
// tests/client.rs — fake SSE server on 127.0.0.1, no external network
use ait::translate::client::{pick_proxy, stream_chat, ClientConfig, TranslateError};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicU64;
fn serve(status: &'static str, body: &'static str) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut buf = [0u8; 1024]; let _ = s.read(&mut buf);
        let _ = s.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
    });
    format!("http://{addr}/v1")
}
fn cfg(base: String) -> ClientConfig { ClientConfig { base_url: base, api_key: "k".into(), model: "m".into(), temperature: 0.2, proxy: None } }
#[test] fn streams_two_deltas() {
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"你\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"好\"}}]}\n\ndata: [DONE]\n\n";
    let mut out = String::new();
    stream_chat(&cfg(serve("200 OK", body)), "s", "u", &AtomicU64::new(0), 0, &mut |d| out.push_str(d)).unwrap();
    assert_eq!(out, "你好");
}
#[test] fn maps_status_codes() {
    let mut none = |_: &str| {};
    assert!(matches!(stream_chat(&cfg(serve("401 Unauthorized", "{}")), "s", "u", &AtomicU64::new(0), 0, &mut none), Err(TranslateError::Unauthorized)));
    assert!(matches!(stream_chat(&cfg(serve("429 Too Many Requests", "{}")), "s", "u", &AtomicU64::new(0), 0, &mut none), Err(TranslateError::RateLimited)));
}
#[test] fn user_messages_are_fixed_copy() {
    assert_eq!(TranslateError::Timeout.user_message(), "网络超时");
    assert_eq!(TranslateError::Unauthorized.user_message(), "Key 或地址无效");
    assert_eq!(TranslateError::RateLimited.user_message(), "限流");
}
#[test] fn pick_proxy_prefers_https_then_http() {
    assert_eq!(pick_proxy("http=1.1.1.1:80;https=2.2.2.2:8443").as_deref(), Some("http://2.2.2.2:8443"));
    assert_eq!(pick_proxy("3.3.3.3:3128").as_deref(), Some("http://3.3.3.3:3128"));
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test --test sse --test client`
Expected: FAIL — `unresolved import ait::translate::sse`

- [ ] **Step 3: 实现**

`parse_sse_line`：循环剥掉前导 `data:`（含其后一个空格）。`stream_chat`：URL = `base_url.trim_end_matches('/')` + `/chat/completions`；请求体 `{"model","temperature","stream":true,"messages":[{"role":"system","content":..},{"role":"user","content":..}]}`；`reqwest::blocking::Client` 超时 60s，`proxy` 为 Some 时 `.proxy(reqwest::Proxy::all(p)?)`；状态码 401/403 → `Unauthorized`，429 → `RateLimited`，其他非 2xx → `Http(code, 首行)`；读流逐行 `parse_sse_line`，每次回调前检查 `cancel.load() != my_id` 则返回 `Ok(())`；超时错误映射 `Timeout`。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test --test sse --test client`
Expected: PASS（8 passed）

- [ ] **Step 5: 提交**

```bash
git add src/translate tests/sse.rs tests/client.rs
git commit -m "feat: sse parsing, streaming client and error mapping"
```

---

### Task 6: 选区过滤与弹窗定位

**Files:**
- Create: `src/capture/mod.rs`, `src/capture/filter.rs`, `src/capture/position.rs`, `tests/filter.rs`, `tests/position.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: 无
- Produces:
  - `pub fn should_translate_release(text: Option<&str>, last: Option<&str>, since_last: std::time::Duration, min: usize, max: usize) -> bool`
  - `pub fn should_translate_hotkey(text: Option<&str>, min: usize) -> bool`
  - `pub struct Rect { pub left: i32, pub top: i32, pub width: i32, pub height: i32 }`
  - `pub fn place(cursor: (i32, i32), size: (i32, i32), area: Rect) -> (i32, i32)`
  - `pub const GAP: i32 = 12;`

- [ ] **Step 1: 写失败测试**

```rust
// tests/filter.rs
use ait::capture::filter::{should_translate_hotkey, should_translate_release};
use std::time::Duration;
const OK: Duration = Duration::from_millis(1000);
#[test] fn release_rejects_short_blank_and_symbol_only() {
    assert!(!should_translate_release(Some("a"), None, OK, 2, 500));
    assert!(!should_translate_release(Some("   "), None, OK, 2, 500));
    assert!(!should_translate_release(Some("!!! ???"), None, OK, 2, 500));
    assert!(!should_translate_release(None, None, OK, 2, 500));
}
#[test] fn release_rejects_cooldown_and_duplicates() {
    assert!(!should_translate_release(Some("hello"), None, Duration::from_millis(399), 2, 500));
    assert!(should_translate_release(Some("hello"), Some("hello"), Duration::from_millis(400), 2, 500));
    assert!(!should_translate_release(Some("hello"), Some("hello"), OK, 2, 500));
}
#[test] fn release_caps_length_but_hotkey_does_not() {
    let long = "a".repeat(5000);
    assert!(!should_translate_release(Some(&long), None, OK, 2, 500));
    assert!(should_translate_hotkey(Some(&long), 2));
}
#[test] fn hotkey_ignores_dedup_and_cooldown() {
    assert!(should_translate_hotkey(Some("hello"), 2));
    assert!(!should_translate_hotkey(Some("a"), 2));
    assert!(!should_translate_hotkey(Some("  "), 2));
}
```

```rust
// tests/position.rs
use ait::capture::position::{place, Rect};
const AREA: Rect = Rect { left: 0, top: 0, width: 1920, height: 1040 };
#[test] fn places_below_right_of_cursor_with_gap() {
    assert_eq!(place((400, 300), (440, 300), AREA), (412, 312));
}
#[test] fn flips_left_and_up_near_edges() {
    assert_eq!(place((1800, 900), (440, 300), AREA), (1348, 588));
}
#[test] fn clamps_into_work_area() {
    assert_eq!(place((0, 0), (440, 300), Rect { left: -1920, top: -200, width: 1920, height: 1040 }), (-1912, -188));
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test --test filter --test position`
Expected: FAIL — `unresolved import ait::capture::filter`

- [ ] **Step 3: 实现**

过滤规则与 v1 一致：trim 后长度在 `[min, max]`、至少一个字母（`char::is_alphabetic`）、`since_last >= 400ms`、文本与上次不同。热键版只校验非空、trim 长度 ≥ min、至少一个字母；无上限、无冷却、不去重。

`place`：`x = cursor.x + GAP`，若 `x + width > area.right` 则 `x = cursor.x - width - GAP`；y 同理；最后把 x/y 钳制进 `[area.left, area.right - width]` 与 `[area.top, area.bottom - height]`（区域小于窗口时贴左上）。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test --test filter --test position`
Expected: PASS（7 passed）

- [ ] **Step 5: 提交**

```bash
git add src/lib.rs src/capture tests/filter.rs tests/position.rs
git commit -m "feat: selection filters and popup placement"
```

---

### Task 7: 设置持久化与 DPAPI 密钥

**Files:**
- Create: `src/settings.rs`, `src/win/mod.rs`, `src/win/dpapi.rs`, `tests/settings.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `Direction`
- Produces:
  - `pub struct Settings { pub base_url: String, pub model: String, pub temperature: f64, pub hotkey: String, pub release_to_translate: bool, pub launch_at_login: bool, pub forced_direction: Option<Direction>, pub min_selection_length: usize, pub max_selection_length: usize, pub proxy: String }`（`Default` 按 Global Constraints）
  - `pub fn load(dir: &Path) -> Settings`、`pub fn save(&self, dir: &Path) -> std::io::Result<()>`
  - `pub fn data_dir() -> PathBuf`（`%APPDATA%\AiTranslateTools`）、`pub fn secret_path() -> PathBuf`、`pub fn glossary_path() -> PathBuf`、`pub fn cache_path() -> PathBuf`
  - `pub fn save_secret(path: &Path, api_key: &str) -> std::io::Result<()>`、`pub fn load_secret(path: &Path) -> Option<String>`

- [ ] **Step 1: 写失败测试**

```rust
// tests/settings.rs
use ait::settings::{load, save, load_secret, save_secret, Settings};
use ait::translate::detect::Direction;
fn dir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ait-set-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&d).unwrap(); d
}
#[test] fn defaults_match_spec() {
    let s = Settings::default();
    assert_eq!(s.base_url, "https://api.openai.com/v1");
    assert_eq!(s.model, "gpt-4o-mini");
    assert_eq!(s.temperature, 0.2);
    assert_eq!(s.hotkey, "Ctrl+Alt+T");
    assert!(!s.release_to_translate);
    assert_eq!(s.forced_direction, None);
    assert_eq!((s.min_selection_length, s.max_selection_length), (2, 500));
    assert_eq!(s.proxy, "");
}
#[test] fn save_writes_pascal_case_and_roundtrips() {
    let d = dir();
    let s = Settings { model: "m2".into(), release_to_translate: true, forced_direction: Some(Direction::ZhToEn), ..Settings::default() };
    save(&s, &d).unwrap();
    let json = std::fs::read_to_string(d.join("settings.json")).unwrap();
    assert!(json.contains("\"Model\"") && json.contains("\"ForcedDirection\""));
    let back = load(&d);
    assert_eq!(back.model, "m2"); assert!(back.release_to_translate);
    assert_eq!(back.forced_direction, Some(Direction::ZhToEn));
}
#[test] fn reads_v1_file_without_proxy_field() {
    let d = dir();
    std::fs::write(d.join("settings.json"), r#"{"BaseUrl":"https://x/v1","Model":"m","Temperature":0.2,"Hotkey":"Ctrl+Alt+T","ReleaseToTranslate":false,"LaunchAtLogin":false,"ForcedDirection":null,"MinSelectionLength":2,"MaxSelectionLength":500}"#).unwrap();
    let s = load(&d); assert_eq!(s.base_url, "https://x/v1"); assert_eq!(s.proxy, "");
}
#[test] fn missing_or_corrupt_file_yields_defaults() {
    assert_eq!(load(&dir()).model, "gpt-4o-mini");
    let d = dir(); std::fs::write(d.join("settings.json"), "{ nope").unwrap();
    assert_eq!(load(&d).model, "gpt-4o-mini");
}
#[test] fn secret_roundtrips_and_is_not_plaintext() {
    let d = dir(); let p = d.join("secret.bin");
    save_secret(&p, "sk-test-1234").unwrap();
    assert_eq!(load_secret(&p).as_deref(), Some("sk-test-1234"));
    assert!(!std::fs::read(&p).unwrap().windows(7).any(|w| w == b"sk-test"));
    assert_eq!(load_secret(&d.join("absent.bin")), None);
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test --test settings`
Expected: FAIL — `unresolved import ait::settings`

- [ ] **Step 3: 实现**

serde `rename_all = "PascalCase"`，`default` 逐字段容错；`load` 捕获读取/解析错误返回默认值。`save` 用 `serde_json::to_string_pretty`，`create_dir_all` 后写文件。

DPAPI：`CryptProtectData` / `CryptUnprotectData`（`CRYPTPROTECT_UI_FORBIDDEN`），输入 UTF-8 字节，输出写入文件；解密失败返回 `None`。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test --test settings`
Expected: PASS（5 passed）

- [ ] **Step 5: 提交**

```bash
git add src/lib.rs src/settings.rs src/win tests/settings.rs
git commit -m "feat: pascal-case settings and dpapi secret store"
```

---

### Task 8: UIA 抓取与剪贴板兜底

**Files:**
- Create: `src/capture/uia.rs`, `src/capture/clipboard.rs`, `tests/capture_helpers.rs`
- Modify: `src/capture/mod.rs`

**Interfaces:**
- Consumes: 无（仅 Win32/COM）
- Produces:
  - `pub struct UiaReader`；`UiaReader::new() -> Option<Self>`；`read_selected_text(&self) -> Option<String>`
  - `pub fn normalize_selected(raw: &str) -> Option<String>`（trim；空 → None）
  - `pub fn is_full_value_selection(selected: &str, value: Option<&str>) -> bool`
  - `pub fn capture_via_clipboard() -> Option<String>`
  - `pub fn accept_after_copy(seq_before: u32, seq_after: u32) -> bool`
  - `pub fn text_from_utf16_bytes(bytes: &[u8]) -> Option<String>`

- [ ] **Step 1: 写失败测试**

```rust
// tests/capture_helpers.rs
use ait::capture::uia::{is_full_value_selection, normalize_selected};
use ait::capture::clipboard::{accept_after_copy, text_from_utf16_bytes};
#[test] fn normalize_trims_and_rejects_blank() {
    assert_eq!(normalize_selected("  hi \r\n"), Some("hi".into()));
    assert_eq!(normalize_selected("   \n"), None);
}
#[test] fn full_value_selection_detected_only_when_equal() {
    assert!(is_full_value_selection("abc", Some("abc")));
    assert!(!is_full_value_selection("ab", Some("abc")));
    assert!(!is_full_value_selection("abc", None));
}
#[test] fn unchanged_sequence_rejects_stale_clipboard() {
    assert!(!accept_after_copy(7, 7));
    assert!(accept_after_copy(7, 8));
}
#[test] fn decodes_utf16le_text() {
    let bytes: Vec<u8> = "hi".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    assert_eq!(text_from_utf16_bytes(&bytes).as_deref(), Some("hi"));
    assert_eq!(text_from_utf16_bytes(&[]), None);
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test --test capture_helpers`
Expected: FAIL — `unresolved import ait::capture::uia`

- [ ] **Step 3: 实现**

UIA：`CoInitializeEx(MTA)`（已初始化则忽略），`CoCreateInstance(&CUIAutomation)`，`GetFocusedElement`，依次尝试 `UIA_TextPatternId`、`UIA_TextPattern2Id` 的 `IUIAutomationTextPattern`，`GetSelection` 后逐 range `GetText(-1)`，拼接、trim。若控件类型为 Edit/ComboBox 且选区等于 `ValuePattern` 全文，返回 None（防止地址栏旧值）。

剪贴板兜底：`EnumClipboardFormats` + `GetClipboardData` + `GlobalSize/GlobalLock` 快照全部 HGLOBAL 格式；遇到 GDI 句柄格式（CF_BITMAP/CF_PALETTE/CF_METAFILEPICT/CF_ENHMETAFILE）或任一格式取数失败 → 直接返回 None，不动剪贴板。快照后记录序列号；等待修饰键释放（上限 150ms）；`SendInput` Ctrl+C；10ms 轮询序列号至 150ms；`accept_after_copy` 通过才读取 `CF_UNICODETEXT`；读取后若当前序列号仍等于复制后的值才恢复快照，否则放弃恢复。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test --test capture_helpers`
Expected: PASS（4 passed）

- [ ] **Step 5: 手动验收（记录到提交说明）**

记事本选中英文 → 热键前先用日志命令 `ait.exe --capture` 打印 `CAPTURE src=uia chars=N ms=N`；Chrome 地址栏（无 TextPattern）应走 `src=clipboard` 且内容正确；剪贴板先放一张截图，再选文本触发 → 应拒绝兜底、截图仍在剪贴板；复制旧文本后不选中直接触发 → 不得返回旧文本。

- [ ] **Step 6: 提交**

```bash
git add src/capture tests/capture_helpers.rs
git commit -m "feat: uia capture with guarded clipboard fallback"
```

---

### Task 9: 翻译流水线与弹窗

**Files:**
- Create: `src/translate/pipeline.rs`, `src/popup.rs`, `ui/popup.slint`, `tests/pipeline.rs`
- Modify: `src/translate/mod.rs`, `src/lib.rs`

**Interfaces:**
- Consumes: `TranslationCache`, `GlossaryStore`, `match_terms`, `build_system_prompt`, `truncate`, `detect`, `stream_chat`, `ClientConfig`, `place`, `Rect`
- Produces:
  - `pub struct Pipeline`，`Pipeline::new(cache: TranslationCache, glossary: GlossaryStore, cfg: ClientConfig)`
  - `pub enum Update { Meta { direction: Direction, truncated: bool }, Delta(String), Final, Cached(String), Error(String) }`
  - `pub fn translate(&self, text: &str, forced: Option<Direction>, cancel: &AtomicU64, my_id: u64, sink: &mut dyn FnMut(Update))`（委托自由函数 `pub fn translate_with(cache: &TranslationCache, glossary: &GlossaryStore, cfg: &ClientConfig, text: &str, forced: Option<Direction>, cancel: &AtomicU64, my_id: u64, sink: &mut dyn FnMut(Update))`）
  - `pub struct Popup`：`Popup::new() -> Option<Self>`、`show(&self, source: &str)`、`begin_stream(&self)`、`append(&self, delta: &str)`、`set_cached(&self)`、`set_truncated(&self)`、`set_error(&self, msg: &str)`、`set_status(&self, msg: &str)`、`hide(&self)`、`set_locked(&self, locked: bool)`、`is_visible(&self) -> bool`
  - `pub fn direction_label(d: Direction) -> &'static str`（`英译中` / `中译英`）

- [ ] **Step 1: 写失败测试**

```rust
// tests/pipeline.rs
use ait::cache::TranslationCache;
use ait::glossary::GlossaryStore;
use ait::translate::client::ClientConfig;
use ait::translate::detect::Direction;
use ait::translate::pipeline::{translate_with, Update};
use std::sync::atomic::AtomicU64;
// translate_with(cache, glossary, cfg, text, forced, cancel, id, sink) 为测试友好的自由函数，Pipeline::translate 委托它
fn tmp_cache() -> TranslationCache {
    TranslationCache::open(&std::env::temp_dir().join(format!("ait-pipe-{}-{}.db", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()))).unwrap()
}
#[test] fn cache_hit_emits_cached_then_final() {
    let cache = tmp_cache();
    let cfg = ClientConfig { base_url: "http://127.0.0.1:9".into(), api_key: "k".into(), model: "m".into(), temperature: 0.2, proxy: None };
    let dir = Direction::EnToZh;
    let key = ait::cache::compute_key("hello", dir, "m", "http://127.0.0.1:9", 0.2, "empty", 1);
    cache.put(&key, "hello", "你好").unwrap();
    let mut seen = vec![];
    translate_with(&cache, &GlossaryStore::empty(), &cfg, "hello", Some(dir), &AtomicU64::new(0), 0, &mut |u| seen.push(u));
    assert!(matches!(seen[0], Update::Meta { .. }));
    assert!(matches!(&seen[1], Update::Cached(t) if t == "你好"));
    assert!(matches!(seen.last(), Some(Update::Final)));
}
#[test] fn truncation_is_reported_in_meta() {
    let cache = tmp_cache();
    let cfg = ClientConfig { base_url: "http://127.0.0.1:9".into(), api_key: "k".into(), model: "m".into(), temperature: 0.2, proxy: None };
    let long = "a".repeat(4001);
    let mut meta = None;
    translate_with(&cache, &GlossaryStore::empty(), &cfg, &long, Some(Direction::EnToZh), &AtomicU64::new(0), 0, &mut |u| {
        if let Update::Meta { truncated, .. } = u { meta = Some(truncated); }
    });
    assert_eq!(meta, Some(true));
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test --test pipeline`
Expected: FAIL — `unresolved import ait::translate::pipeline`

- [ ] **Step 3: 实现**

`translate_with`：`truncate` → 方向 = `forced.unwrap_or_else(|| detect(...))` → `match_terms` → `build_system_prompt` → `compute_key` → `Update::Meta` → 命中发 `Cached` + `Final`；未命中 `stream_chat` 累积并逐段 `Update::Delta`，结束后非空则 `put`，最后 `Final`；错误发 `Update::Error(e.user_message())`。

`popup.slint`：440x300 深色圆角窗，`source-text`、`result-text`、`status-text`、`cached-visible`、`truncated-visible`、`locked`、`error-text` 属性与 `copy-clicked`/`retry-clicked`/`lock-clicked` 回调；像 v1 一样：源文本单行省略、点击展开。

`popup.rs`：取 HWND 后加 `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`，`SetWindowPos` 置顶并按 `place` 定位（DPI 缩放用 `GetDpiForWindow`）；前台窗口轮询 600ms 检测失焦隐藏（锁定除外）；8s 自动隐藏；`set_locked` 切换自动关闭；不安装全局键盘钩子（Esc/Ctrl+C 只在弹窗被点击激活后由 Slint 按键处理）。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test --test pipeline`
Expected: PASS（2 passed）

Run: `cargo build --release`
Expected: exit 0

- [ ] **Step 5: 手动验收**

用真实 Key 触发一次流式翻译：首字 <1s 出现；弹窗出现时在原应用继续打字，字符必须落在原应用；点击弹窗后 Esc 关闭、Ctrl+C 复制；点"重试"内容不重复；锁定后切换窗口不消失。

- [ ] **Step 6: 提交**

```bash
git add src/translate src/popup.rs ui/popup.slint tests/pipeline.rs src/lib.rs
git commit -m "feat: streaming pipeline and non-activating popup"
```

---

### Task 10: 装配：热键、托盘、单实例、松手即译与发布验收

**Files:**
- Create: `src/capture/hotkey.rs`, `src/capture/mouse_hook.rs`, `src/tray.rs`, `src/app.rs`, `src/settings_window.rs`, `ui/settings.slint`, `tests/hotkey.rs`, `tests/drag.rs`
- Modify: `src/lib.rs`, `src/main.rs`, `README.md`

**Interfaces:**
- Consumes: 全部前序模块
- Produces:
  - `pub fn parse_hotkey(spec: &str) -> Option<(u32, u32)>`（修饰位 + 虚拟键码）
  - `pub fn is_valid_hotkey(spec: &str) -> bool`（至少一个修饰键；末段为单字母/数字/F1–F24）
  - `pub fn is_drag(down: (i32, i32), up: (i32, i32)) -> bool`（距离² ≥ 16）
  - `pub fn run()`（main 调用；建单实例、装配状态、进事件循环）

- [ ] **Step 1: 写失败测试**

```rust
// tests/hotkey.rs
use ait::capture::hotkey::{is_valid_hotkey, parse_hotkey};
#[test] fn parses_ctrl_alt_t() { assert_eq!(parse_hotkey("Ctrl+Alt+T"), Some((0x0002 | 0x0001, 0x54))); }
#[test] fn parses_win_shift_f5() { assert_eq!(parse_hotkey("Win+Shift+F5"), Some((0x0008 | 0x0004, 0x74))); }
#[test] fn rejects_no_modifier_or_unknown_key() {
    assert!(!is_valid_hotkey("T"));
    assert!(!is_valid_hotkey("Ctrl+Alt+"));
    assert!(!is_valid_hotkey("Ctrl+Alt+F25"));
    assert!(is_valid_hotkey("Ctrl+Alt+T"));
}
```

```rust
// tests/drag.rs
use ait::capture::mouse_hook::is_drag;
#[test] fn requires_four_pixel_movement() { assert!(!is_drag((10, 10), (13, 11))); assert!(is_drag((10, 10), (14, 10))); }
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test --test hotkey --test drag`
Expected: FAIL — `unresolved import ait::capture::hotkey`

- [ ] **Step 3: 实现**

`hotkey.rs`：`RegisterHotKey` 在捕获线程的消息窗口上；`WM_HOTKEY` 转成事件发回主线程。`mouse_hook.rs`：`SetWindowsHookExW(WH_MOUSE_LL)`，记录 `WM_LBUTTONDOWN` 坐标，`WM_LBUTTONUP` 时 `is_drag` 通过才发事件；前台窗口属于本进程时忽略。

`tray.rs`：message-only 窗口 + `Shell_NotifyIconW`，菜单 `翻译 / 设置 / 退出`，双击开设置；未配置 Key 时热键触发发气泡 `先配置 API Key` 并打开设置。

`app.rs`：持有 `Settings`、`TranslationCache`、`GlossaryStore`、`Popup`、捕获线程句柄；热键用 `should_translate_hotkey`，松手用 `should_translate_release`（400ms 冷却 + 去重 + 2–500）；每次翻译 `fetch_add(1)` 生成请求号取消旧请求；保存设置后重建 `ClientConfig`、重注册热键、同步 HKCU Run。

`settings_window.rs` + `ui/settings.slint`：字段 BaseUrl、API Key（masked）、Model、Temperature、Hotkey、方向下拉、松手开关、开机自启、代理（空=系统）、术语表按钮（写默认 CSV 并用 `notepad` 打开）、清空缓存按钮（调 `cache.clear()`）、测试连接按钮。

`README.md` 更新为 Rust 版：构建命令、体积/内存/启动实测、数据目录、手动验收清单。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test`
Expected: 全部 PASS（约 41 passed）

Run: `cargo build --release; ./scripts/check-size.ps1`
Expected: `OK <n>MB`，exit 0

- [ ] **Step 5: 端到端验收与预算复测**

按 Review Focus 顺序逐项过：图片在剪贴板时选文本触发（不得清空）；旧文本残留（不得误译）；弹窗出现时在原应用继续输入；>4000 字符热键翻译并出现"已截断"；空白选区无反应。然后测冷启动（连续 3 次取中位）、私有内存、工作集，写入 README。

- [ ] **Step 6: 提交**

```bash
git add src ui README.md tests/hotkey.rs tests/drag.rs
git commit -m "feat: tray, hotkeys, release-to-translate and acceptance notes"
```

---

## 交付检查

- `cargo test` 全绿，`scripts/check-size.ps1` exit 0。
- README 记录实测 exe 体积、私有内存、工作集、冷启动。
- 手动验收清单逐项打勾（图片/文件剪贴板、旧剪贴板、焦点、超长文本、DPI、多显示器）。
- 分支 `feat/rust-rewrite` 合并前跑一次整体 review。
