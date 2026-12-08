using System.Text;
using FlaUI.UIA3;

namespace AiTranslate.App.Selection;

public sealed class UiaSelectionReader : ISelectionReader
{
    public string? ReadSelectedText()
    {
        try
        {
            using var automation = new UIA3Automation();
            var focused = automation.FocusedElement();
            if (focused is null)
                return null;

            if (focused.Patterns.Text.TryGetPattern(out var textPattern))
            {
                var text = ReadRanges(textPattern);
                if (!string.IsNullOrWhiteSpace(text))
                    return text;
            }

            if (focused.Patterns.Text2.TryGetPattern(out var text2Pattern))
            {
                var text = ReadRanges(text2Pattern);
                if (!string.IsNullOrWhiteSpace(text))
                    return text;
            }
        }
        catch (Exception)
        {
            return null;
        }

        return null;
    }

    private static string ReadRanges(FlaUI.Core.Patterns.ITextPattern pattern)
    {
        var builder = new StringBuilder();
        foreach (var range in pattern.GetSelection())
        {
            try
            {
                builder.Append(range.GetText(-1));
            }
            catch (Exception)
            {
            }
        }

        return builder.ToString().Trim();
    }
}
