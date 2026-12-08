using System.IO;
using System.Net.Http;
using System.Runtime.InteropServices;
using AiTranslate.App.Popup;
using AiTranslate.App.Selection;
using AiTranslate.Core.Cache;
using AiTranslate.Core.Glossary;
using AiTranslate.Core.Interaction;
using AiTranslate.Core.Pipeline;
using AiTranslate.Core.Settings;
using AiTranslate.Core.Translation;

namespace AiTranslate.App;

public sealed class AppComposition : IDisposable
{
    private const int MinDragPixelsSquared = 16;

    private readonly SelectionCapture _capture;
    private readonly MouseHook _mouseHook = new();
    private readonly TranslationCache _cache;
    private readonly HttpClient _http;

    private string? _lastText;
    private DateTime _lastAt = DateTime.MinValue;

    public AppSettings Settings { get; }

    public PopupController Popup { get; }

    public AppComposition(AppSettings settings, string apiKey)
    {
        Settings = settings;

        _http = new HttpClient { Timeout = TimeSpan.FromSeconds(60) };
        var options = settings.ToOpenAiOptions(apiKey);
        _cache = new TranslationCache(AppPaths.CachePath);
        var chat = new OpenAiCompatibleClient(options, _http);

        GlossaryStore LoadGlossary() =>
            File.Exists(AppPaths.GlossaryPath) ? GlossaryStore.Load(AppPaths.GlossaryPath) : GlossaryStore.Empty;

        var pipeline = new TranslationPipeline(chat, _cache, LoadGlossary, options);
        Popup = new PopupController((text, ct) => pipeline.TranslateAsync(text, Settings.ForcedDirection, ct));
        _capture = new SelectionCapture(new UiaSelectionReader(), new ClipboardSelectionReader());

        _mouseHook.LeftButtonUp += OnLeftButtonUp;
        SetReleaseToTranslate(settings.ReleaseToTranslate);
    }

    public void TranslateSelected() => CaptureAndShow(releaseMode: false);

    public void ClearCache() => _cache.Clear();

    public void SetReleaseToTranslate(bool enabled)
    {
        if (enabled)
            _mouseHook.Start();
        else
            _mouseHook.Stop();
    }

    public void Dispose()
    {
        _mouseHook.Dispose();
        Popup.Dispose();
        _cache.Dispose();
        _http.Dispose();
    }

    private void CaptureAndShow(bool releaseMode)
    {
        string? text;
        try
        {
            text = _capture.Capture();
        }
        catch
        {
            return;
        }

        if (text is null)
            return;

        var now = DateTime.UtcNow;
        var accepted = releaseMode
            ? SelectionFilter.ShouldTranslate(
                text, _lastText, now - _lastAt, Settings.MinSelectionLength, Settings.MaxSelectionLength)
            : SelectionFilter.ForHotkey(text, Settings.MinSelectionLength);

        if (!accepted)
            return;

        _lastText = text;
        _lastAt = now;
        Popup.Show(text);
    }

    private void OnLeftButtonUp(object? sender, MouseGestureEventArgs e)
    {
        var dx = e.Up.X - e.Down.X;
        var dy = e.Up.Y - e.Down.Y;
        if (dx * dx + dy * dy < MinDragPixelsSquared)
            return;

        var dispatcher = System.Windows.Application.Current?.Dispatcher;
        if (dispatcher is null)
            return;

        dispatcher.BeginInvoke(() =>
        {
            if (Popup.ContainsCursor())
                return;

            if (ForegroundBelongsToSelf())
                return;

            CaptureAndShow(releaseMode: true);
        });
    }

    private static bool ForegroundBelongsToSelf()
    {
        var hwnd = GetForegroundWindow();
        if (hwnd == IntPtr.Zero)
            return false;

        GetWindowThreadProcessId(hwnd, out var processId);
        return processId == (uint)Environment.ProcessId;
    }

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
}
