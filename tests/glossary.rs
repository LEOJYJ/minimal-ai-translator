use minimal_ai_translator::glossary::{match_terms, sha12, GlossaryEntry, GlossaryStore};
use minimal_ai_translator::translate::detect::Direction;
fn store(csv: &str) -> GlossaryStore {
    let dir = std::env::temp_dir().join(format!("mat-gloss-{}", std::process::id()));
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
#[test] fn en_to_zh_keeps_repeated_occurrences() {
    let e = vec![GlossaryEntry { source: "token".into(), target: "令牌".into() }];
    assert_eq!(match_terms("token token", &e, Direction::EnToZh).len(), 2);
}
#[test] fn duplicate_glossary_rows_both_hit() {
    let e = vec![
        GlossaryEntry { source: "token".into(), target: "令牌".into() },
        GlossaryEntry { source: "token".into(), target: "令牌".into() },
    ];
    assert_eq!(match_terms("token", &e, Direction::EnToZh).len(), 2);
}
