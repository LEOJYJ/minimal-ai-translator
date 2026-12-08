using System.IO;
using System.Net.Http;
using System.Windows;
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

    public void TranslateSelected()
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
        if (!SelectionFilter.ShouldTranslate(
                text, _lastText, now - _lastAt, Settings.MinSelectionLength, Settings.MaxSelectionLength))
            return;

        _lastText = text;
        _lastAt = now;
        Popup.Show(text);
    }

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

    private void OnLeftButtonUp(object? sender, EventArgs e)
    {
        var dispatcher = System.Windows.Application.Current?.Dispatcher;
        if (dispatcher is null)
            return;

        dispatcher.BeginInvoke(() =>
        {
            if (Popup.ContainsCursor())
                return;

            TranslateSelected();
        });
    }
}
