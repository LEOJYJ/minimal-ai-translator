using AiTranslate.Core.Selection;
using Xunit;

namespace AiTranslate.Core.Tests.Selection;

public class ClipboardPayloadTests
{
    [Fact]
    public void HasText_true_only_for_non_empty_text()
    {
        Assert.True(new ClipboardPayload("abc", null, false).HasText);
        Assert.False(new ClipboardPayload(null, null, false).HasText);
        Assert.False(new ClipboardPayload("", null, false).HasText);
    }

    [Fact]
    public void HasFiles_reflects_file_list()
    {
        Assert.True(new ClipboardPayload(null, [@"C:\a.txt"], false).HasFiles);
        Assert.False(new ClipboardPayload(null, null, false).HasFiles);
        Assert.False(new ClipboardPayload(null, [], false).HasFiles);
    }

    [Fact]
    public void Any_content_detected()
    {
        Assert.False(ClipboardPayload.Empty.HasAnyContent);
        Assert.True(new ClipboardPayload(null, null, true).HasAnyContent);
        Assert.True(new ClipboardPayload("x", null, false).HasAnyContent);
    }
}
