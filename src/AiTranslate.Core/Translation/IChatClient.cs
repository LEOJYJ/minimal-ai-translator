namespace AiTranslate.Core.Translation;

public interface IChatClient
{
    IAsyncEnumerable<string> StreamAsync(
        string systemPrompt,
        string userText,
        CancellationToken ct = default);
}
