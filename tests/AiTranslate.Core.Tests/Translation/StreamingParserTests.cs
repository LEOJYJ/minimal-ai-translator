using AiTranslate.Core.Translation;
using Xunit;

namespace AiTranslate.Core.Tests.Translation;

public class StreamingParserTests
{
    [Fact]
    public void Parses_content_delta()
    {
        var deltas = StreamingParser.ParseSseDataLine(
            "data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}");
        Assert.Equal(["你好"], deltas);
    }

    [Fact]
    public void Ignores_done_blank_and_non_data_lines()
    {
        Assert.Empty(StreamingParser.ParseSseDataLine("data: [DONE]"));
        Assert.Empty(StreamingParser.ParseSseDataLine(""));
        Assert.Empty(StreamingParser.ParseSseDataLine(": keep-alive"));
    }

    [Fact]
    public void Ignores_empty_delta_and_truncated_json()
    {
        Assert.Empty(StreamingParser.ParseSseDataLine("data: {\"choices\":[{\"delta\":{}}]}"));
        Assert.Empty(StreamingParser.ParseSseDataLine("data: {\"choices\":[{\"delta\""));
    }

    [Fact]
    public void Multiple_data_prefixes_in_one_line_are_all_parsed()
    {
        var deltas = StreamingParser.ParseSseDataLine(
            "data: {\"choices\":[{\"delta\":{\"content\":\"A\"}}]} data: {\"choices\":[{\"delta\":{\"content\":\"B\"}}]}");
        Assert.Equal(["A", "B"], deltas);
    }
}
