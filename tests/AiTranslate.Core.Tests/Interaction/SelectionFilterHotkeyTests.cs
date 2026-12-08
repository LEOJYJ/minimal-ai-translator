using AiTranslate.Core.Interaction;
using Xunit;

namespace AiTranslate.Core.Tests.Interaction;

public class SelectionFilterHotkeyTests
{
    [Fact]
    public void Hotkey_accepts_long_text_beyond_release_cap()
    {
        var text = new string('a', 5000);
        Assert.True(SelectionFilter.ForHotkey(text));
    }

    [Fact]
    public void Hotkey_accepts_same_text_as_before()
    {
        Assert.True(SelectionFilter.ForHotkey("hello"));
    }

    [Theory]
    [InlineData(null, false)]
    [InlineData("", false)]
    [InlineData("   ", false)]
    [InlineData("!!!", false)]
    [InlineData("a", false)]
    [InlineData("hi", true)]
    public void Hotkey_checks_content_and_minimum_length(string? text, bool expected)
        => Assert.Equal(expected, SelectionFilter.ForHotkey(text));

    [Fact]
    public void Release_filter_still_caps_at_500()
    {
        var text = new string('a', 501);
        Assert.False(SelectionFilter.ShouldTranslate(text, null, TimeSpan.FromSeconds(5)));
    }
}
