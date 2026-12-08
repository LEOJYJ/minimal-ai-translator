using System.Text;
using FlaUI.Core.AutomationElements;
using FlaUI.Core.Definitions;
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
                    return IsFullValueSelection(focused, text) ? null : text;
            }

            if (focused.Patterns.Text2.TryGetPattern(out var text2Pattern))
            {
                var text = ReadRanges(text2Pattern);
                if (!string.IsNullOrWhiteSpace(text))
                    return IsFullValueSelection(focused, text) ? null : text;
            }
        }
        catch (Exception)
        {
            return null;
        }

        return null;
    }

    /// <summary>
    /// 浏览器地址栏、PDF 画布等控件会把整个值当作"选区"报回来，且常常是上一次的内容。
    /// 只在这个窄条件下判定为陈旧值，交给剪贴板兜底去取真实选区。
    /// </summary>
    private static bool IsFullValueSelection(AutomationElement element, string selected)
    {
        if (element.ControlType is not (ControlType.Edit or ControlType.ComboBox))
            return false;

        if (!element.Patterns.Value.TryGetPattern(out var valuePattern))
            return false;

        string? value;
        try
        {
            value = valuePattern.Value?.Value;
        }
        catch (Exception)
        {
            return false;
        }

        return !string.IsNullOrEmpty(value)
               && string.Equals(value.Trim(), selected.Trim(), StringComparison.Ordinal);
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
