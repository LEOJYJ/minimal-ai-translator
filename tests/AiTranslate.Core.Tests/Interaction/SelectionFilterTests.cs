using AiTranslate.Core.Interaction;
using Xunit;

namespace AiTranslate.Core.Tests.Interaction;

public class SelectionFilterTests
{
    [Theory]
    [InlineData("hello", true)]
    [InlineData("hi", true)]
    [InlineData("h", false)]
    [InlineData("   ", false)]
    [InlineData(null, false)]
    [InlineData("!!!", false)]
    public void Filter_checks_length_and_content(string? text, bool expected)
        => Assert.Equal(expected, SelectionFilter.ShouldTranslate(text, null, TimeSpan.FromSeconds(5)));

    [Fact]
    public void Filter_rejects_too_fast_and_duplicate()
    {
        Assert.False(SelectionFilter.ShouldTranslate("hello", null, TimeSpan.FromMilliseconds(100)));
        Assert.False(SelectionFilter.ShouldTranslate("hello", "hello", TimeSpan.FromSeconds(5)));
    }

    [Fact]
    public void Filter_accepts_different_text_after_cooldown()
        => Assert.True(SelectionFilter.ShouldTranslate("world", "hello", TimeSpan.FromSeconds(5)));

    [Fact]
    public void Filter_rejects_over_500_chars()
        => Assert.False(SelectionFilter.ShouldTranslate(new string('a', 501), null, TimeSpan.FromSeconds(5)));
}
