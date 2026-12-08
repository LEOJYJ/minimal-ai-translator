using System.Net.Http.Headers;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;

namespace AiTranslate.Core.Translation;

public sealed class OpenAiCompatibleClient : IChatClient
{
    private readonly OpenAiOptions _options;
    private readonly HttpClient _http;

    public OpenAiCompatibleClient(OpenAiOptions options, HttpClient http)
    {
        _options = options;
        _http = http;
    }

    public async IAsyncEnumerable<string> StreamAsync(
        string systemPrompt,
        string userText,
        [EnumeratorCancellation] CancellationToken ct = default)
    {
        var url = _options.BaseUrl.TrimEnd('/') + "/chat/completions";
        var body = JsonSerializer.Serialize(new
        {
            model = _options.Model,
            temperature = _options.Temperature,
            stream = true,
            messages = new object[]
            {
                new { role = "system", content = systemPrompt },
                new { role = "user", content = userText },
            },
        });

        using var request = new HttpRequestMessage(HttpMethod.Post, url);
        request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", _options.ApiKey);
        request.Content = new StringContent(body, Encoding.UTF8, "application/json");

        using var response = await _http.SendAsync(
            request, HttpCompletionOption.ResponseHeadersRead, ct);

        if (!response.IsSuccessStatusCode)
        {
            var errorBody = await response.Content.ReadAsStringAsync(ct);
            throw new InvalidOperationException(
                $"HTTP {(int)response.StatusCode}: {ShortestErrorLine(errorBody)}");
        }

        await using var stream = await response.Content.ReadAsStreamAsync(ct);
        using var reader = new StreamReader(stream, Encoding.UTF8);

        while (await reader.ReadLineAsync(ct) is { } line)
        {
            foreach (var delta in StreamingParser.ParseSseDataLine(line))
                yield return delta;
        }
    }

    private static string ShortestErrorLine(string body)
    {
        try
        {
            using var doc = JsonDocument.Parse(body);
            if (doc.RootElement.TryGetProperty("error", out var error)
                && error.TryGetProperty("message", out var message)
                && message.ValueKind == JsonValueKind.String)
            {
                var lines = (message.GetString() ?? string.Empty)
                    .Split('\n', StringSplitOptions.RemoveEmptyEntries)
                    .Select(l => l.Trim())
                    .Where(l => l.Length > 0)
                    .ToList();
                if (lines.Count > 0)
                    return lines.OrderBy(l => l.Length).First();
            }
        }
        catch (JsonException)
        {
            // 非 JSON 错误体，走下面的兜底。
        }

        var fallback = body.Trim();
        if (fallback.Length == 0)
            return "无响应内容";
        return fallback.Length > 120 ? fallback[..120] : fallback;
    }
}
