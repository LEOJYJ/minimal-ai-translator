using AiTranslate.Core.Language;

namespace AiTranslate.Core.Tests.Language;

public class LanguageDetectorTests
{
    [Theory]
    [InlineData("你好世界", LanguagePair.ZhToEn)]
    [InlineData("Hello world", LanguagePair.EnToZh)]
    [InlineData("用 Rust 写一个 CLI", LanguagePair.ZhToEn)]
    [InlineData("こんにちは", LanguagePair.EnToZh)]
    [InlineData("123 !@#", LanguagePair.EnToZh)]
    [InlineData("", LanguagePair.EnToZh)]
    public void Detect_returns_expected_pair(string text, LanguagePair expected)
        => Assert.Equal(expected, LanguageDetector.Detect(text));

    [Fact]
    public void ContainsCjk_true_for_chinese_punctuation_and_hanzi()
        => Assert.True(LanguageDetector.ContainsCjk("，中文。"));

    [Fact]
    public void ContainsCjk_false_for_fullwidth_latin()
        => Assert.False(LanguageDetector.ContainsCjk("ＡＢＣ"));
}
