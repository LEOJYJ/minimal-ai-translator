//! Streaming translation pipeline: truncate, detect, glossary, cache, stream.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::cache::{compute_key, TranslationCache};
use crate::glossary::{match_terms, GlossaryStore};

use super::client::{stream_chat, ClientConfig};
use super::detect::{detect, Direction};
use super::prompt::{build_system_prompt, truncate, PROMPT_VERSION};

/// One observable step of a translation run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    /// Start of a run: resolved direction and whether the input was cut.
    Meta {
        /// Translation direction used for this run.
        direction: Direction,
        /// Whether [`truncate`] shortened the input.
        truncated: bool,
    },
    /// One streamed slice of the translation.
    Delta(String),
    /// The run finished successfully.
    Final,
    /// The run was served from the cache.
    Cached(String),
    /// The run failed; the message is ready for display.
    Error(String),
}

/// Human-readable label for `direction`.
pub fn direction_label(direction: Direction) -> &'static str {
    match direction {
        Direction::EnToZh => "英译中",
        Direction::ZhToEn => "中译英",
    }
}

/// Cached-glossary bundle for repeated translation requests.
pub struct Pipeline {
    cache: TranslationCache,
    glossary: GlossaryStore,
    cfg: ClientConfig,
}

impl Pipeline {
    /// Build a pipeline from an open cache, a loaded glossary and client settings.
    pub fn new(cache: TranslationCache, glossary: GlossaryStore, cfg: ClientConfig) -> Self {
        Self {
            cache,
            glossary,
            cfg,
        }
    }

    /// Translate `text`, reporting progress to `sink`.
    pub fn translate(
        &self,
        text: &str,
        forced: Option<Direction>,
        cancel: &AtomicU64,
        my_id: u64,
        sink: &mut dyn FnMut(Update),
    ) {
        translate_with(
            &self.cache,
            &self.glossary,
            &self.cfg,
            text,
            forced,
            cancel,
            my_id,
            sink,
        );
    }
}

/// Test-friendly free function behind [`Pipeline::translate`].
///
/// Emits [`Update::Meta`] first, then either the cached target and
/// [`Update::Final`], or streamed [`Update::Delta`] slices followed by
/// [`Update::Final`]. A failed request emits [`Update::Error`] and stops. A run
/// superseded through `cancel` is abandoned without caching or a final update.
pub fn translate_with(
    cache: &TranslationCache,
    glossary: &GlossaryStore,
    cfg: &ClientConfig,
    text: &str,
    forced: Option<Direction>,
    cancel: &AtomicU64,
    my_id: u64,
    sink: &mut dyn FnMut(Update),
) {
    let (sent, truncated) = truncate(text);
    let direction = forced.unwrap_or_else(|| detect(&sent));
    let terms = match_terms(&sent, &glossary.entries, direction);
    let system = build_system_prompt(direction, &terms);
    let key = compute_key(
        &sent,
        direction,
        &cfg.model,
        &cfg.base_url,
        cfg.temperature,
        &glossary.version,
        PROMPT_VERSION,
    );

    sink(Update::Meta {
        direction,
        truncated,
    });

    if let Some(cached) = cache.get(&key) {
        sink(Update::Cached(cached));
        sink(Update::Final);
        return;
    }

    let mut full = String::new();
    let result = stream_chat(cfg, &system, &sent, cancel, my_id, &mut |delta| {
        full.push_str(delta);
        sink(Update::Delta(delta.to_string()));
    });

    if let Err(error) = result {
        sink(Update::Error(error.user_message()));
        return;
    }

    if cancel.load(Ordering::SeqCst) != my_id {
        return;
    }

    if !full.is_empty() {
        let _ = cache.put(&key, &sent, &full);
    }
    sink(Update::Final);
}
