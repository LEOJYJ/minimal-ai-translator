using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using AiTranslate.Core.Interaction;
using AiTranslate.Core.Language;
using AiTranslate.Core.Pipeline;

namespace AiTranslate.App.Popup;

public sealed class PopupController : IDisposable
{
    private const int AutoHideSeconds = 8;

    private readonly Func<string, CancellationToken, IAsyncEnumerable<TranslationUpdate>> _translate;
    private readonly DispatcherTimer _hideTimer;
    private readonly DispatcherTimer _foregroundTimer;

    private TranslatePopup? _popup;
    private CancellationTokenSource? _cts;
    private IntPtr _ownerForeground;
    private string _sourceText = string.Empty;
    private bool _streaming;

    public PopupController(Func<string, CancellationToken, IAsyncEnumerable<TranslationUpdate>> translate)
    {
        _translate = translate;

        _hideTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(AutoHideSeconds) };
        _hideTimer.Tick += (_, _) =>
        {
            _hideTimer.Stop();
            if (!_streaming && _popup is { IsVisible: true, Locked: false })
                _popup.Hide();
        };

        _foregroundTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(600) };
        _foregroundTimer.Tick += (_, _) => CheckForeground();
    }

    public void Show(string sourceText)
    {
        _sourceText = sourceText;
        EnsurePopup();
        _popup!.Prepare(sourceText, null);
        Position(_popup);
        _popup.Show();

        _ownerForeground = GetForegroundWindow();
        _foregroundTimer.Start();
        StartTranslation();
    }

    public void Hide()
    {
        _foregroundTimer.Stop();
        _hideTimer.Stop();
        _cts?.Cancel();
        _popup?.Hide();
    }

    public bool ContainsCursor()
    {
        if (_popup is not { IsVisible: true })
            return false;

        var cursor = System.Windows.Forms.Cursor.Position;
        var dpi = VisualTreeHelper.GetDpi(_popup);
        var left = _popup.Left * dpi.DpiScaleX;
        var top = _popup.Top * dpi.DpiScaleY;
        var width = _popup.ActualWidth * dpi.DpiScaleX;
        var height = _popup.ActualHeight * dpi.DpiScaleY;

        return cursor.X >= left && cursor.X <= left + width
            && cursor.Y >= top && cursor.Y <= top + height;
    }

    public void Dispose()
    {
        _cts?.Cancel();
        _cts?.Dispose();
        _foregroundTimer.Stop();
        _hideTimer.Stop();
        _popup?.Close();
    }

    private void EnsurePopup()
    {
        if (_popup is not null)
            return;

        _popup = new TranslatePopup();
        _popup.RetryRequested += (_, _) => StartTranslation();
    }

    private async void StartTranslation()
    {
        if (_popup is null)
            return;

        _cts?.Cancel();
        _cts?.Dispose();
        _cts = new CancellationTokenSource();
        var ct = _cts.Token;
        var source = _sourceText;
        var popup = _popup;

        _streaming = true;
        _hideTimer.Stop();
        popup.BeginStream();

        try
        {
            await foreach (var update in _translate(source, ct).WithCancellation(ct))
            {
                if (ct.IsCancellationRequested)
                    return;

                popup.SetStatus(update.Direction == LanguagePair.EnToZh ? "英译中" : "中译英");

                if (update.Truncated)
                    popup.SetTruncated();

                if (update.CacheHit)
                    popup.SetCached();

                if (update.Delta.Length > 0)
                    popup.Append(update.Delta);

                if (update.IsFinal)
                    break;
            }
        }
        catch (OperationCanceledException)
        {
            if (!ct.IsCancellationRequested)
                popup.SetError("网络超时");
        }
        catch (Exception ex)
        {
            popup.SetError(MapError(ex));
        }
        finally
        {
            if (!ct.IsCancellationRequested)
            {
                _streaming = false;
                _hideTimer.Start();
            }
        }
    }

    private static string MapError(Exception exception)
    {
        var message = ShortestLine(exception.Message);
        if (message.Contains("401", StringComparison.Ordinal) || message.Contains("403", StringComparison.Ordinal))
            return "Key 或地址无效";
        if (message.Contains("429", StringComparison.Ordinal))
            return "限流";
        return message;
    }

    private static string ShortestLine(string message)
    {
        var lines = message.Split('\n', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        return lines.Length == 0 ? "翻译失败" : lines[0];
    }

    private void CheckForeground()
    {
        if (_popup is not { IsVisible: true })
        {
            _foregroundTimer.Stop();
            return;
        }

        var foreground = GetForegroundWindow();
        if (foreground == _ownerForeground)
            return;

        var own = new WindowInteropHelper(_popup).Handle;
        if (foreground == own)
        {
            _ownerForeground = own;
            return;
        }

        if (!_popup.Locked)
            _popup.Hide();
    }

    private static void Position(TranslatePopup popup)
    {
        var cursor = System.Windows.Forms.Cursor.Position;
        var screen = System.Windows.Forms.Screen.FromPoint(cursor);
        var area = new WorkArea(
            screen.WorkingArea.Left, screen.WorkingArea.Top,
            screen.WorkingArea.Width, screen.WorkingArea.Height);

        var dpi = VisualTreeHelper.GetDpi(popup);
        var widthPx = popup.Width * dpi.DpiScaleX;
        var heightPx = popup.Height * dpi.DpiScaleY;

        var (left, top) = PopupPositioner.Place(cursor.X, cursor.Y, widthPx, heightPx, area);
        popup.Left = left / dpi.DpiScaleX;
        popup.Top = top / dpi.DpiScaleY;
    }

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();
}
