using System.Text;
using AiTranslate.Core.Glossary;
using AiTranslate.Core.Language;

namespace AiTranslate.Core.Tests.Glossary;

public class GlossaryTests
{
    private static readonly GlossaryEntry[] Entries =
    [
        new("Transformer", "变换器"),
        new("token", "词元"),
    ];

    [Fact]
    public void EnToZh_matches_source_column_and_keeps_order()
    {
        var hits = GlossaryMatcher.Match("A Transformer uses token.", Entries, LanguagePair.EnToZh);
        Assert.Equal([("Transformer", "变换器"), ("token", "词元")], hits);
    }

    [Fact]
    public void ZhToEn_matches_target_column_and_reverses_mapping()
    {
        var hits = GlossaryMatcher.Match("这个变换器吃词元", Entries, LanguagePair.ZhToEn);
        Assert.Equal([("变换器", "Transformer"), ("词元", "token")], hits);
    }

    [Fact]
    public void EnToZh_is_case_insensitive_and_word_bounded()
    {
        Assert.Empty(GlossaryMatcher.Match("transformers", Entries, LanguagePair.EnToZh));
        Assert.Single(GlossaryMatcher.Match("TOKEN", Entries, LanguagePair.EnToZh));
    }

    [Fact]
    public void No_hit_returns_empty()
        => Assert.Empty(GlossaryMatcher.Match("nothing here", Entries, LanguagePair.EnToZh));

    [Fact]
    public void Load_reads_bom_csv_and_skips_blank_and_comment_lines()
    {
        var path = Path.GetTempFileName();
        File.WriteAllText(path, "\uFEFFsource,target\r\nTransformer,变换器\r\n\r\n#comment,x\r\n", Encoding.UTF8);
        var store = GlossaryStore.Load(path);
        Assert.Single(store.Entries);
        Assert.Equal("变换器", store.Entries[0].Target);
        Assert.Equal(12, store.Version.Length);
    }

    [Fact]
    public void Load_missing_file_returns_empty_store()
    {
        var store = GlossaryStore.Load(Path.Combine(Path.GetTempPath(), Guid.NewGuid() + ".csv"));
        Assert.Empty(store.Entries);
        Assert.Equal("empty", store.Version);
    }
}
