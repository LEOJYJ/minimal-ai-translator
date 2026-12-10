use minimal_ai_translator::translate::detect::{contains_cjk, detect, Direction};
#[test] fn plain_english_is_en_to_zh() { assert_eq!(detect("hello world"), Direction::EnToZh); }
#[test] fn chinese_is_zh_to_en() { assert_eq!(detect("你好，世界"), Direction::ZhToEn); }
#[test] fn mixed_prefers_zh_to_en() { assert_eq!(detect("hello 世界"), Direction::ZhToEn); }
#[test] fn fullwidth_latin_is_not_cjk() { assert!(!contains_cjk("ＡＢＣ１２３")); }
#[test] fn ideographic_space_counts_as_cjk() { assert!(contains_cjk("　")); }
#[test] fn empty_is_en_to_zh() { assert_eq!(detect(""), Direction::EnToZh); }
