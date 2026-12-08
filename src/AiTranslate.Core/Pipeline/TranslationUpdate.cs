using AiTranslate.Core.Language;

namespace AiTranslate.Core.Pipeline;

public sealed record TranslationUpdate(
    string Delta,
    bool CacheHit,
    bool Truncated,
    LanguagePair Direction,
    bool IsFinal);
