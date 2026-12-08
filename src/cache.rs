//! SQLite-backed translation cache.
//!
//! Keys must stay byte-identical to the v1 (C#) implementation so both
//! versions share `cache.db` without migration.

use std::fmt::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};

use crate::translate::detect::Direction;

/// Maximum number of rows kept in the cache before the oldest are evicted.
pub const MAX_ENTRIES: i64 = 2000;

/// Field separator used when building the key material.
const FIELD_SEPARATOR: char = '\u{1f}';

/// Persistent key/value store for finished translations.
pub struct TranslationCache {
    conn: Connection,
}

impl TranslationCache {
    /// Open (or create) the cache database at `path`.
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(dir);
            }
        }

        let conn = Connection::open(path)?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS cache (key TEXT PRIMARY KEY, source TEXT, target TEXT, created INTEGER)",
            [],
        )?;
        Ok(Self { conn })
    }

    /// Return the cached translation for `key`, if present.
    pub fn get(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT target FROM cache WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .ok()
    }

    /// Store a translation and evict the oldest rows beyond [`MAX_ENTRIES`].
    pub fn put(&self, key: &str, source: &str, target: &str) -> rusqlite::Result<()> {
        // v1 stores Unix epoch milliseconds; sharing `cache.db` requires the same
        // unit, otherwise reused v1 rows always rank newer than new seconds rows.
        let created = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as i64)
            .unwrap_or(0);

        self.conn.execute(
            "INSERT OR REPLACE INTO cache (key, source, target, created) VALUES (?1, ?2, ?3, ?4)",
            params![key, source, target, created],
        )?;

        let excess = self.count() - MAX_ENTRIES;
        if excess > 0 {
            self.conn.execute(
                "DELETE FROM cache WHERE key IN (SELECT key FROM cache ORDER BY created, rowid LIMIT ?1)",
                [excess],
            )?;
        }
        Ok(())
    }

    /// Number of rows currently stored.
    pub fn count(&self) -> i64 {
        self.conn
            .query_row("SELECT COUNT(*) FROM cache", [], |row| row.get(0))
            .unwrap_or(0)
    }

    /// Remove every cached translation.
    pub fn clear(&self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM cache", [])?;
        Ok(())
    }
}

/// Build the v1-compatible cache key for one translation request.
///
/// The seven fields are joined with `U+001F` in this order: sent text,
/// direction, model, base URL, temperature, glossary version, prompt version.
/// The result is the lowercase hex SHA-256 of those UTF-8 bytes.
pub fn compute_key(
    sent: &str,
    direction: Direction,
    model: &str,
    base_url: &str,
    temperature: f64,
    glossary_version: &str,
    prompt_version: u32,
) -> String {
    let direction = match direction {
        Direction::EnToZh => "EnToZh",
        Direction::ZhToEn => "ZhToEn",
    };
    let temperature = temperature.to_string();
    let statement = format!(
        "{sent}{FIELD_SEPARATOR}{direction}{FIELD_SEPARATOR}{model}{FIELD_SEPARATOR}{base_url}{FIELD_SEPARATOR}{temperature}{FIELD_SEPARATOR}{glossary_version}{FIELD_SEPARATOR}{prompt_version}"
    );

    let digest = Sha256::digest(statement.as_bytes());
    let mut key = String::with_capacity(64);
    for byte in digest {
        let _ = write!(key, "{byte:02x}");
    }
    key
}
