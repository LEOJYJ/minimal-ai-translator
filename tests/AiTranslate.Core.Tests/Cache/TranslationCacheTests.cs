using AiTranslate.Core.Cache;
using AiTranslate.Core.Language;
using AiTranslate.Core.Translation;
using Xunit;

namespace AiTranslate.Core.Tests.Cache;

public class TranslationCacheTests
{
    private static readonly OpenAiOptions Opt = new("https://x.test/v1", "k", "m1", 0.2);

    private static TranslationCache NewCache(out string path)
    {
        path = Path.Combine(Path.GetTempPath(), Guid.NewGuid() + ".db");
        return new TranslationCache(path);
    }

    [Fact]
    public void Put_then_TryGet_returns_value()
    {
        using var c = NewCache(out _);
        var key = TranslationCache.ComputeKey("hello", LanguagePair.EnToZh, Opt, "g1", 1);
        c.Put(key, "hello", "你好");
        Assert.True(c.TryGet(key, out var t));
        Assert.Equal("你好", t);
    }

    [Fact]
    public void Missing_key_returns_false()
    {
        using var c = NewCache(out _);
        Assert.False(c.TryGet("nope", out _));
    }

    [Fact]
    public void Key_changes_with_model_baseurl_temperature_glossary_and_prompt()
    {
        var a = TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt, "g1", 1);
        Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt with { Model = "m2" }, "g1", 1));
        Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt with { BaseUrl = "u2" }, "g1", 1));
        Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt with { Temperature = 0.9 }, "g1", 1));
        Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt, "g2", 1));
        Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.EnToZh, Opt, "g1", 2));
        Assert.NotEqual(a, TranslationCache.ComputeKey("x", LanguagePair.ZhToEn, Opt, "g1", 1));
    }

    [Fact]
    public void Cache_survives_reopen()
    {
        using (var c = NewCache(out var path))
        {
            var key = TranslationCache.ComputeKey("hello", LanguagePair.EnToZh, Opt, "g1", 1);
            c.Put(key, "hello", "你好");
            using var reopened = new TranslationCache(path);
            Assert.True(reopened.TryGet(key, out _));
        }
    }

    [Fact]
    public void Exceeding_max_rows_evicts_oldest()
    {
        using var c = new TranslationCache(
            Path.Combine(Path.GetTempPath(), Guid.NewGuid() + ".db"), maxRows: 2);
        for (var i = 0; i < 3; i++)
            c.Put(TranslationCache.ComputeKey("t" + i, LanguagePair.EnToZh, Opt, "g1", 1), "t" + i, "v" + i);

        Assert.Equal(2, c.Count);
        Assert.False(c.TryGet(TranslationCache.ComputeKey("t0", LanguagePair.EnToZh, Opt, "g1", 1), out _));
        Assert.True(c.TryGet(TranslationCache.ComputeKey("t2", LanguagePair.EnToZh, Opt, "g1", 1), out _));
    }
}
