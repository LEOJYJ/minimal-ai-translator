use minimal_ai_translator::cache::TranslationCache;
use minimal_ai_translator::glossary::GlossaryStore;
use minimal_ai_translator::translate::client::ClientConfig;
use minimal_ai_translator::translate::detect::Direction;
use minimal_ai_translator::translate::pipeline::{translate_with, Update};
use std::sync::atomic::AtomicU64;
// translate_with(cache, glossary, cfg, text, forced, cancel, id, sink) 为测试友好的自由函数，Pipeline::translate 委托它
fn tmp_cache() -> TranslationCache {
    TranslationCache::open(&std::env::temp_dir().join(format!("mat-pipe-{}-{}.db", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()))).unwrap()
}
#[test] fn cache_hit_emits_cached_then_final() {
    let cache = tmp_cache();
    let cfg = ClientConfig { base_url: "http://127.0.0.1:9".into(), api_key: "k".into(), model: "m".into(), temperature: 0.2, proxy: None };
    let dir = Direction::EnToZh;
    let key = minimal_ai_translator::cache::compute_key("hello", dir, "m", "http://127.0.0.1:9", 0.2, "empty", 1);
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
