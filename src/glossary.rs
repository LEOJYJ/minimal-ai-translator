//! Glossary CSV loading, version fingerprinting, and term matching.

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::translate::detect::Direction;

/// Version reported when the glossary has no usable entries.
const EMPTY_VERSION: &str = "empty";

/// One glossary pair: `source` is the English term, `target` the Chinese one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlossaryEntry {
    /// English source column.
    pub source: String,
    /// Chinese target column.
    pub target: String,
}

/// Parsed glossary file plus a fingerprint of its raw bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlossaryStore {
    /// Entries in file order.
    pub entries: Vec<GlossaryEntry>,
    /// First twelve lowercase hex digits of the file's SHA-256, or `empty`.
    pub version: String,
}

impl GlossaryStore {
    /// Build an empty store with version `empty`.
    pub fn empty() -> Self {
        Self {
            entries: Vec::new(),
            version: EMPTY_VERSION.to_string(),
        }
    }

    /// Load a CSV glossary from `path`.
    ///
    /// A missing file, unreadable bytes, invalid UTF-8 or a file with no usable
    /// entries all yield [`GlossaryStore::empty`]. A loaded store reports
    /// [`sha12`] of the raw file bytes as its version.
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else {
            return Self::empty();
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            return Self::empty();
        };
        let entries = parse(text);
        if entries.is_empty() {
            return Self::empty();
        }
        Self {
            entries,
            version: sha12(&bytes),
        }
    }
}

/// First twelve lowercase hex digits of the SHA-256 of `bytes`.
pub fn sha12(bytes: &[u8]) -> String {
    use std::fmt::Write;

    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex.truncate(12);
    hex
}

/// Parse CSV text: optional BOM, optional `source,target` header, `#` comments
/// and blank lines are skipped. Each remaining line splits at the first comma;
/// both cells are trimmed and lines with an empty cell are dropped.
fn parse(text: &str) -> Vec<GlossaryEntry> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut entries = Vec::new();

    for (index, raw) in body.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if index == 0 && line.eq_ignore_ascii_case("source,target") {
            continue;
        }
        let Some((source, target)) = line.split_once(',') else {
            continue;
        };
        let (source, target) = (source.trim(), target.trim());
        if source.is_empty() || target.is_empty() {
            continue;
        }
        entries.push(GlossaryEntry {
            source: source.to_string(),
            target: target.to_string(),
        });
    }

    entries
}

/// Find glossary hits in `text` for `direction`, ordered by first position.
///
/// `EnToZh` compares the `source` column case-insensitively at word
/// boundaries: the characters around a hit must not be alphanumeric or `_`,
/// mirroring `\b` for English terms. `ZhToEn` searches the `target` column and
/// reverses the pair, so every result is `(term found in text, replacement)`.
/// Results are de-duplicated by pair and keep the order of their first
/// occurrence.
pub fn match_terms(
    text: &str,
    entries: &[GlossaryEntry],
    direction: Direction,
) -> Vec<(String, String)> {
    let mut hits: Vec<(usize, String, String)> = Vec::new();

    match direction {
        Direction::EnToZh => {
            for (offset, _) in text.char_indices() {
                for entry in entries {
                    let source = entry.source.as_str();
                    if source.is_empty() {
                        continue;
                    }
                    let Some(len) = prefix_len_ci(&text[offset..], source) else {
                        continue;
                    };
                    if has_word_boundary(text, offset, len) {
                        hits.push((offset, entry.source.clone(), entry.target.clone()));
                    }
                }
            }
        }
        Direction::ZhToEn => {
            for entry in entries {
                if entry.target.is_empty() {
                    continue;
                }
                for (offset, _) in text.match_indices(&entry.target) {
                    hits.push((offset, entry.target.clone(), entry.source.clone()));
                }
            }
        }
    }

    hits.sort_by_key(|(offset, _, _)| *offset);

    let mut result: Vec<(String, String)> = Vec::new();
    for (_, source, target) in hits {
        if !result.iter().any(|(s, t)| s == &source && t == &target) {
            result.push((source, target));
        }
    }
    result
}

/// Return the byte length of the prefix of `hay` that matches `needle`,
/// compared by lowercase characters, or `None` when it does not match.
fn prefix_len_ci(hay: &str, needle: &str) -> Option<usize> {
    let mut hay_chars = hay.chars();
    let mut len = 0;
    for n in needle.chars() {
        let h = hay_chars.next()?;
        if !eq_ignore_case(h, n) {
            return None;
        }
        len += h.len_utf8();
    }
    Some(len)
}

fn eq_ignore_case(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

/// Return `true` when no alphanumeric or `_` character touches the match.
fn has_word_boundary(text: &str, start: usize, len: usize) -> bool {
    let before = text[..start]
        .chars()
        .next_back()
        .map_or(true, |c| !is_word_char(c));
    let after = text[start + len..]
        .chars()
        .next()
        .map_or(true, |c| !is_word_char(c));
    before && after
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
