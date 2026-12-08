namespace AiTranslate.Core.Interaction;

public readonly record struct WorkArea(double Left, double Top, double Width, double Height);

public static class PopupPositioner
{
    private const double Gap = 12;

    public static (double Left, double Top) Place(
        double cursorX,
        double cursorY,
        double width,
        double height,
        WorkArea area)
    {
        var left = cursorX + Gap;
        var top = cursorY + Gap;

        if (left + width > area.Left + area.Width)
            left = cursorX - width - Gap;

        if (top + height > area.Top + area.Height)
            top = cursorY - height - Gap;

        left = Math.Clamp(left, area.Left, Math.Max(area.Left, area.Left + area.Width - width));
        top = Math.Clamp(top, area.Top, Math.Max(area.Top, area.Top + area.Height - height));

        return (left, top);
    }
}
