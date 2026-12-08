namespace AiTranslate.Core.Interaction;

public static class SelectionFilter
{
    public static readonly TimeSpan Cooldown = TimeSpan.FromMilliseconds(400);

    /// <summary>
    /// 显式触发（热键、托盘菜单）使用：不做长度上限，不做过期与重复抑制，
    /// 超长文本交由 TranslationPipeline 截断。
    /// </summary>
    public static bool ForHotkey(string? text, int minLength = 2)
    {
        if (string.IsNullOrWhiteSpace(text))
            return false;

        var trimmed = text.Trim();
        if (trimmed.Length < minLength)
            return false;

        return trimmed.Any(char.IsLetter);
    }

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
