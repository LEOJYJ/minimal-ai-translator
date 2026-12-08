//! Behaviour tests for the SQLite translation cache.
//!
//! The five tests from the task brief are kept verbatim; `key_matches_v1_literal`
//! pins the cache-key byte format to the v1 (C#) implementation.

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
