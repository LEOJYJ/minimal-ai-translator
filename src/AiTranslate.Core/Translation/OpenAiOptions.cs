namespace AiTranslate.Core.Translation;

public sealed record OpenAiOptions(
    string BaseUrl,
    string ApiKey,
    string Model,
    double Temperature = 0.2);
