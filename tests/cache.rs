//! Behaviour tests for the SQLite translation cache.
//!
//! The five tests from the task brief are kept verbatim; `key_matches_v1_literal`
//! pins the cache-key byte format to the v1 (C#) implementation.

use minimal_ai_translator::cache::{compute_key, TranslationCache, MAX_ENTRIES};
use minimal_ai_translator::translate::detect::Direction;
fn tmp() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("mat-cache-{}-{}.db", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()))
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
#[test] fn key_matches_v1_literal() {
    // SHA-256 of b"hello\x1fEnToZh\x1fm\x1fu\x1f0.2\x1fempty\x1f1",
    // cross-checked with an independent SHA-256 implementation.
    assert_eq!(key("hello"), "652fc12786e837047f1bbb47fb35109f208a2a624f5d0b7eeeb7fe8a3083a956");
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

#[test] fn corrupt_database_falls_back_and_stays_usable() {
    let p = tmp();
    std::fs::write(&p, b"this is not a sqlite database").unwrap();
    let (c, degraded) = TranslationCache::open_with_fallback(&p);
    assert!(degraded, "a corrupt database must report degraded mode");
    c.put(&key("hello"), "hello", "你好").unwrap();
    assert_eq!(c.get(&key("hello")).as_deref(), Some("你好"));
    assert!(c.clear().is_ok(), "clearing a recovered cache must succeed");
    let replaced = std::fs::read(&p).map(|bytes| bytes.starts_with(b"SQLite format 3\0")).unwrap_or(false);
    assert!(replaced || !p.exists(), "corrupt file must be replaced or removed");
}

#[test] fn fallback_constructor_keeps_persistence_when_healthy() {
    let p = tmp();
    let (c, degraded) = TranslationCache::open_with_fallback(&p);
    assert!(!degraded, "a healthy database is not degraded");
    c.put("k", "s", "t").unwrap();
    drop(c);
    let (c, degraded) = TranslationCache::open_with_fallback(&p);
    assert!(!degraded);
    assert_eq!(c.get("k").as_deref(), Some("t"));
}

// Insert rows directly, bypassing `put`, to simulate databases written by other
// versions (v1 stores `created` as Unix epoch milliseconds).
fn seed(path: &std::path::Path, rows: impl IntoIterator<Item = (String, i64)>) {
    let mut conn = rusqlite::Connection::open(path).unwrap();
    conn.execute(
        "CREATE TABLE IF NOT EXISTS cache (key TEXT PRIMARY KEY, source TEXT, target TEXT, created INTEGER)",
        [],
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    {
        let mut stmt = tx
            .prepare("INSERT OR REPLACE INTO cache (key, source, target, created) VALUES (?1, 's', 't', ?2)")
            .unwrap();
        for (key, created) in rows {
            stmt.execute(rusqlite::params![key, created]).unwrap();
        }
    }
    tx.commit().unwrap();
}

#[test] fn reused_v1_millisecond_db_keeps_new_entry() {
    let p = tmp();
    let v1_ms = 1_700_000_000_000i64;
    seed(&p, (0..MAX_ENTRIES).map(|i| (format!("old{i}"), v1_ms + i)));
    let c = TranslationCache::open(&p).unwrap();
    c.put("new", "s", "t").unwrap();
    assert!(c.get("new").is_some(), "new entry must survive eviction on a v1 DB");
    assert_eq!(c.count(), MAX_ENTRIES);
    assert!(c.get("old0").is_none(), "oldest v1 row is evicted instead");
}

#[test] fn eviction_orders_mixed_timestamp_units() {
    let p = tmp();
    // One row in seconds (as future time, so a seconds writer would rank it newest),
    // the rest in milliseconds. Eviction must compare the numbers, not the units.
    seed(
        &p,
        std::iter::once(("ms-oldest".to_string(), 1_600_000_000_000))
            .chain(std::iter::once(("seconds-newer".to_string(), 2_000_000_000)))
            .chain((0..MAX_ENTRIES - 2).map(|i| (format!("ms{i}"), 1_700_000_000_000 + i))),
    );
    let c = TranslationCache::open(&p).unwrap();
    c.put("new", "s", "t").unwrap();
    assert!(c.get("new").is_some());
    assert_eq!(c.count(), MAX_ENTRIES);
    assert!(c.get("seconds-newer").is_none(), "smallest created value goes first");
    assert!(c.get("ms-oldest").is_some(), "millisecond row is numerically newer");
}
