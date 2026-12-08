using System.Text.Json;

namespace AiTranslate.Core.Translation;

public static class StreamingParser
{
    private const string DataPrefix = "data:";

    public static IReadOnlyList<string> ParseSseDataLine(string line)
    {
        var deltas = new List<string>();
        if (string.IsNullOrWhiteSpace(line))
            return deltas;

        var index = 0;
        while (true)
        {
            var at = line.IndexOf(DataPrefix, index, StringComparison.Ordinal);
            if (at < 0)
                break;

            var start = at + DataPrefix.Length;
            var next = line.IndexOf(DataPrefix, start, StringComparison.Ordinal);
            var payload = (next < 0 ? line[start..] : line[start..next]).Trim();
            index = next < 0 ? line.Length : next;

            if (payload.Length == 0 || payload == "[DONE]" || payload.StartsWith(':'))
                continue;

            TryAddDelta(payload, deltas);
        }

        return deltas;
    }

    private static void TryAddDelta(string payload, List<string> deltas)
    {
        try
        {
            using var doc = JsonDocument.Parse(payload);
            if (!doc.RootElement.TryGetProperty("choices", out var choices))
                return;
            if (choices.GetArrayLength() == 0)
                return;
            if (!choices[0].TryGetProperty("delta", out var delta))
                return;
            if (!delta.TryGetProperty("content", out var content))
                return;
            if (content.ValueKind != JsonValueKind.String)
                return;

            var text = content.GetString();
            if (!string.IsNullOrEmpty(text))
                deltas.Add(text);
        }
        catch (JsonException)
        {
            // 残缺的 chunk 直接跳过，后续 chunk 仍可解析。
        }
    }
}
