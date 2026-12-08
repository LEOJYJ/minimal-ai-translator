namespace AiTranslate.App.Selection;

public sealed class SelectionCapture
{
    private readonly ISelectionReader _primary;
    private readonly ISelectionReader _fallback;

    public SelectionCapture(ISelectionReader primary, ISelectionReader fallback)
    {
        _primary = primary;
        _fallback = fallback;
    }

    public string? Capture()
    {
        try
        {
            var text = _primary.ReadSelectedText();
            if (!string.IsNullOrWhiteSpace(text))
                return text.Trim();
        }
        catch (Exception)
        {
        }

        try
        {
            var text = _fallback.ReadSelectedText();
            return string.IsNullOrWhiteSpace(text) ? null : text.Trim();
        }
        catch (Exception)
        {
            return null;
        }
    }
}
