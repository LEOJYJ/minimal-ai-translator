namespace AiTranslate.Core.Selection;

public sealed record ClipboardPayload(string? Text, string[]? Files, bool HasImage)
{
    public static ClipboardPayload Empty { get; } = new(null, null, false);

    public bool HasText => !string.IsNullOrEmpty(Text);

    public bool HasFiles => Files is { Length: > 0 };

    public bool HasAnyContent => HasText || HasFiles || HasImage;
}
