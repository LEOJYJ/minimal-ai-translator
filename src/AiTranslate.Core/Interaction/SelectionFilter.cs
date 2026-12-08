namespace AiTranslate.Core.Interaction;

public static class SelectionFilter
{
    public static readonly TimeSpan Cooldown = TimeSpan.FromMilliseconds(400);

    public static bool ShouldTranslate(
        string? text,
        string? lastText,
        TimeSpan sinceLast,
        int minLength = 2,
        int maxLength = 500)
    {
        if (string.IsNullOrWhiteSpace(text))
            return false;

        var trimmed = text.Trim();
        if (trimmed.Length < minLength || trimmed.Length > maxLength)
            return false;

        if (!trimmed.Any(char.IsLetter))
            return false;

        if (sinceLast < Cooldown)
            return false;

        return text != lastText;
    }
}
