using System.Runtime.CompilerServices;
using AiTranslate.Core.Cache;
using AiTranslate.Core.Glossary;
using AiTranslate.Core.Language;
using AiTranslate.Core.Pipeline;
using AiTranslate.Core.Translation;
using Xunit;

namespace AiTranslate.Core.Tests.Pipeline;

public class TranslationPipelineTests
{
    private static readonly OpenAiOptions Opt = new("https://x.test/v1", "k", "m1", 0.2);

    private static TranslationPipeline NewPipeline(IChatClient chat, out TranslationCache cache)
    {
        cache = new TranslationCache(Path.Combine(Path.GetTempPath(), Guid.NewGuid() + ".db"));
        return new TranslationPipeline(chat, cache, () => GlossaryStore.Empty, Opt);
    }

    private sealed class FakeChat(params string[] deltas) : IChatClient
    {
        public async IAsyncEnumerable<string> StreamAsync(
            string systemPrompt, string userText, [EnumeratorCancellation] CancellationToken ct = default)
        {
            foreach (var delta in deltas)
            {
                await Task.Yield();
                yield return delta;
            }
        }
    }

    private sealed class CountingChat(string text) : IChatClient
    {
        public int Calls { get; private set; }

        public async IAsyncEnumerable<string> StreamAsync(
            string systemPrompt, string userText, [EnumeratorCancellation] CancellationToken ct = default)
        {
            Calls++;
            await Task.Yield();
            yield return text;
        }
    }

    private sealed class CapturingChat : IChatClient
    {
        public string? LastUserText { get; private set; }

        public async IAsyncEnumerable<string> StreamAsync(
            string systemPrompt, string userText, [EnumeratorCancellation] CancellationToken ct = default)
        {
            LastUserText = userText;
            await Task.Yield();
            yield return "ok";
        }
    }

    [Fact]
    public async Task Cache_miss_streams_all_deltas_then_final()
    {
        var chat = new FakeChat("你", "好");
        var p = NewPipeline(chat, out var cache);
        var updates = await p.TranslateAsync("hello world", null).ToListAsync();

        Assert.Equal(LanguagePair.EnToZh, updates[0].Direction);
        Assert.False(updates[0].CacheHit);
        Assert.Equal("你好", string.Concat(updates.Where(u => !u.IsFinal).Select(u => u.Delta)));
        Assert.True(updates[^1].IsFinal);
        Assert.Equal(1, cache.Count);
    }

    [Fact]
    public async Task Second_call_for_same_text_hits_cache_and_skips_chat()
    {
        var chat = new CountingChat("你好");
        var p = NewPipeline(chat, out _);
        await p.TranslateAsync("hello", null).ToListAsync();
        var second = await p.TranslateAsync("hello", null).ToListAsync();

        Assert.Equal(1, chat.Calls);
        Assert.Contains(second, u => u.CacheHit && u.Delta == "你好");
        Assert.True(second[^1].IsFinal);
    }

    [Fact]
    public async Task Forced_direction_overrides_detection()
    {
        var p = NewPipeline(new FakeChat("x"), out _);
        var updates = await p.TranslateAsync("你好", LanguagePair.EnToZh).ToListAsync();
        Assert.Equal(LanguagePair.EnToZh, updates[0].Direction);
    }

    [Fact]
    public async Task Long_text_is_truncated_flagged_and_cached_by_sent_text()
    {
        var chat = new CapturingChat();
        var p = NewPipeline(chat, out _);
        var longText = new string('a', 4100);
        var updates = await p.TranslateAsync(longText, null).ToListAsync();

        Assert.True(updates[0].Truncated);
        Assert.Equal(4000, chat.LastUserText!.Length);
    }

    [Fact]
    public async Task Glossary_terms_reach_the_prompt()
    {
        var csv = Path.Combine(Path.GetTempPath(), Guid.NewGuid() + ".csv");
        await File.WriteAllTextAsync(csv, "source,target\nTransformer,变换器\n");
        var store = GlossaryStore.Load(csv);
        var chat = new CapturingPromptChat();
        using var cache = new TranslationCache(Path.Combine(Path.GetTempPath(), Guid.NewGuid() + ".db"));
        var p = new TranslationPipeline(chat, cache, () => store, Opt);

        await p.TranslateAsync("A Transformer", null).ToListAsync();

        Assert.Contains("Transformer => 变换器", chat.SystemPrompt);
    }

    private sealed class CapturingPromptChat : IChatClient
    {
        public string? SystemPrompt { get; private set; }

        public async IAsyncEnumerable<string> StreamAsync(
            string systemPrompt, string userText, [EnumeratorCancellation] CancellationToken ct = default)
        {
            SystemPrompt = systemPrompt;
            await Task.Yield();
            yield return "x";
        }
    }
}
