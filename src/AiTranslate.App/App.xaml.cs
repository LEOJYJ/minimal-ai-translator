using System.IO;
using System.Threading;
using System.Windows;
using System.Windows.Interop;
using AiTranslate.App.Settings;
using AiTranslate.App.Tray;
using AiTranslate.Core.Settings;
using Microsoft.Win32;

namespace AiTranslate.App;

public partial class App : System.Windows.Application
{
    private const string MutexName = "AiTranslateTools.SingleInstance";
    private const string ShowSettingsEventName = "AiTranslateTools.ShowSettings";
    private const string RunKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string RunValueName = "AiTranslateTools";

    private Mutex? _mutex;
    private EventWaitHandle? _showSettingsEvent;
    private HwndSource? _hwndSource;
    private TrayIconHost? _tray;
    private HotkeyManager? _hotkeys;
    private SecretStore? _secrets;
    private AppSettings _settings = new();
    private AppComposition? _composition;
    private bool _settingsOpen;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);

        _mutex = new Mutex(true, MutexName, out var createdNew);
        _showSettingsEvent = new EventWaitHandle(false, EventResetMode.AutoReset, ShowSettingsEventName);

        if (!createdNew)
        {
            _showSettingsEvent.Set();
            _mutex.Dispose();
            _mutex = null;
            Shutdown();
            return;
        }

        Directory.CreateDirectory(AppPaths.SettingsDir);
        _settings = AppSettings.Load(AppPaths.SettingsDir);
        _secrets = new SecretStore(AppPaths.SecretPath);

        _hwndSource = new HwndSource(new HwndSourceParameters("AiTranslateToolsHidden")
        {
            Width = 1,
            Height = 1,
            WindowStyle = 0,
        });

        _tray = new TrayIconHost();
        _tray.TranslateRequested += (_, _) => Translate();
        _tray.SettingsRequested += (_, _) => ShowSettings();
        _tray.ExitRequested += (_, _) => Shutdown();

        _hotkeys = new HotkeyManager(_hwndSource.Handle);
        _hotkeys.Pressed += (_, _) => Translate();
        if (!_hotkeys.Register(_settings.Hotkey))
            _settings.Hotkey = string.Empty;

        SyncStartupEntry();
        RebuildComposition();

        var listener = new Thread(ListenForSecondInstance) { IsBackground = true };
        listener.Start();

        if (_secrets.Load() is null)
            ShowSettings();
    }

    private void RebuildComposition()
    {
        _composition?.Dispose();
        _composition = new AppComposition(_settings, _secrets?.Load() ?? string.Empty);
    }

    private void ListenForSecondInstance()
    {
        while (true)
        {
            _showSettingsEvent?.WaitOne();
            Dispatcher.Invoke(ShowSettings);
        }
    }

    private void Translate()
    {
        _composition?.TranslateSelected();
    }

    private void ShowSettings()
    {
        if (_settingsOpen)
            return;

        _settingsOpen = true;
        try
        {
            var window = new SettingsWindow(
                _settings,
                _secrets?.Load() ?? string.Empty,
                AppPaths.SettingsDir,
                _composition is null ? null : _composition.ClearCache)
            {
                Topmost = true,
                ShowActivated = true,
            };

            if (window.ShowDialog() == true)
            {
                _settings = window.Settings;
                _settings.Save(AppPaths.SettingsDir);
                if (!string.IsNullOrWhiteSpace(window.ApiKey))
                    _secrets?.Save(window.ApiKey);

                _hotkeys?.Unregister();
                if (_hotkeys is not null && !_hotkeys.Register(_settings.Hotkey))
                    _settings.Hotkey = string.Empty;

                SyncStartupEntry();
                RebuildComposition();
            }
        }
        finally
        {
            _settingsOpen = false;
        }
    }

    private void SyncStartupEntry()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKeyPath, writable: true);
            if (key is null)
                return;

            if (_settings.LaunchAtLogin && !string.IsNullOrEmpty(Environment.ProcessPath))
                key.SetValue(RunValueName, Environment.ProcessPath);
            else
                key.DeleteValue(RunValueName, throwOnMissingValue: false);
        }
        catch (Exception ex) when (ex is UnauthorizedAccessException or System.Security.SecurityException)
        {
            // 开机自启失败不影响主功能，静默。
        }
    }

    protected override void OnExit(ExitEventArgs e)
    {
        _composition?.Dispose();
        _hotkeys?.Dispose();
        _tray?.Dispose();
        _hwndSource?.Dispose();
        _showSettingsEvent?.Dispose();
        _mutex?.Dispose();
        base.OnExit(e);
    }
}
