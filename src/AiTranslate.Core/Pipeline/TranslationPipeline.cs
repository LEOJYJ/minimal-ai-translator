using System.Runtime.CompilerServices;
using System.Text;
using AiTranslate.Core.Cache;
using AiTranslate.Core.Glossary;
using AiTranslate.Core.Language;
using AiTranslate.Core.Prompting;
using AiTranslate.Core.Translation;

namespace AiTranslate.Core.Pipeline;

public sealed class TranslationPipeline
{
    private readonly IChatClient _chat;
    private readonly TranslationCache _cache;
    private readonly Func<GlossaryStore> _glossary;
    private readonly OpenAiOptions _options;

    public TranslationPipeline(
        IChatClient chat,
        TranslationCache cache,
        Func<GlossaryStore> glossary,
        OpenAiOptions options)
    {
        _chat = chat;
        _cache = cache;
        _glossary = glossary;
        _options = options;
    }

    public async IAsyncEnumerable<TranslationUpdate> TranslateAsync(
        string text,
        LanguagePair? forcedDirection,
        [EnumeratorCancellation] CancellationToken ct = default)
    {
        var sentText = PromptBuilder.Truncate(text, out var truncated);
        var direction = forcedDirection ?? LanguageDetector.Detect(sentText);
        var glossary = _glossary();
        var terms = GlossaryMatcher.Match(sentText, glossary.Entries, direction);
        var systemPrompt = PromptBuilder.BuildSystemPrompt(direction, terms);
        var key = TranslationCache.ComputeKey(
            sentText, direction, _options, glossary.Version, PromptBuilder.Version);

        yield return new TranslationUpdate(string.Empty, false, truncated, direction, false);

        if (_cache.TryGet(key, out var cached))
        {
            yield return new TranslationUpdate(cached, true, truncated, direction, false);
            yield return new TranslationUpdate(string.Empty, true, truncated, direction, true);
            yield break;
        }

        var builder = new StringBuilder();
        await foreach (var delta in _chat.StreamAsync(systemPrompt, sentText, ct).WithCancellation(ct))
        {
            builder.Append(delta);
            yield return new TranslationUpdate(delta, false, truncated, direction, false);
        }

        var full = builder.ToString();
        if (full.Length > 0)
            _cache.Put(key, sentText, full);

        yield return new TranslationUpdate(string.Empty, false, truncated, direction, true);
    }
}
