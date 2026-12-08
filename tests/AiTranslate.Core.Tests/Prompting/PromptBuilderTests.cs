using AiTranslate.Core.Language;
using AiTranslate.Core.Prompting;

namespace AiTranslate.Core.Tests.Prompting;

public class PromptBuilderTests
{
    [Fact]
    public void System_prompt_names_target_language()
    {
        var zh = PromptBuilder.BuildSystemPrompt(LanguagePair.EnToZh, []);
        Assert.Contains("中文", zh);
        var en = PromptBuilder.BuildSystemPrompt(LanguagePair.ZhToEn, []);
        Assert.Contains("English", en);
    }

    [Fact]
    public void System_prompt_forbids_explanation_and_keeps_markdown()
    {
        var p = PromptBuilder.BuildSystemPrompt(LanguagePair.EnToZh, []);
        Assert.Contains("不要解释", p);
        Assert.Contains("代码块", p);
    }

    [Fact]
    public void Terms_are_injected_as_source_equal_target()
    {
        var p = PromptBuilder.BuildSystemPrompt(LanguagePair.EnToZh, [("Transformer", "变换器")]);
        Assert.Contains("Transformer => 变换器", p);
    }

    [Fact]
    public void No_terms_means_no_glossary_section()
        => Assert.DoesNotContain("术语", PromptBuilder.BuildSystemPrompt(LanguagePair.EnToZh, []));

    [Fact]
    public void Truncate_cuts_at_4000_and_reports()
    {
        var text = new string('a', 4500);
        var cut = PromptBuilder.Truncate(text, out var truncated);
        Assert.Equal(4000, cut.Length);
        Assert.True(truncated);
    }

    [Fact]
    public void Truncate_leaves_short_text_untouched()
    {
        var cut = PromptBuilder.Truncate("hi", out var truncated);
        Assert.Equal("hi", cut);
        Assert.False(truncated);
    }
}
